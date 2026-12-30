use flate2::read::ZlibDecoder;
use serde_json::{Value, json};
use std::{cell::Cell, io::Read, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::{Instant, sleep_until},
};

const HZ: u32 = 30;
const PACKED: u32 = 1 << 31;
const MAX: usize = 2 << 20;
type Rx = Box<dyn AsyncRead + Unpin>;
type Tx = Box<dyn AsyncWrite + Unpin>;

pub struct Pipes {
    pub input: (Tx, Rx),
    pub play: (Tx, Rx),
    pub terrain: Option<(Tx, Rx)>,
    pub datagrams: Option<(quinn::Connection, quinn::Connection)>,
}

pub struct Trace {
    inputs: Vec<Vec<u8>>,
    snapshots: Vec<Vec<u8>>,
    terrain: Vec<Vec<u8>>,
}

fn size(raw: u32) -> usize {
    let n = (raw & !PACKED) as usize;
    assert!((1..=MAX).contains(&n));
    n
}

impl Trace {
    pub fn load(mut data: &[u8]) -> Self {
        let mut frames = Vec::new();
        while !data.is_empty() {
            let n = size(u32::from_le_bytes(data[..4].try_into().unwrap()));
            let (frame, tail) = data.split_at(n + 4);
            frames.push(frame.to_vec());
            data = tail;
        }
        assert!(!frames.is_empty() && frames.len().is_multiple_of(3));
        let terrain = frames.split_off(frames.len() * 2 / 3);
        let snapshots = frames.split_off(terrain.len());
        Self {
            inputs: frames,
            snapshots,
            terrain,
        }
    }
}

fn tick(i: usize) -> Duration {
    Duration::from_secs_f64(i as f64 / f64::from(HZ))
}

async fn read(rx: &mut (impl AsyncRead + Unpin)) -> Vec<u8> {
    let header = rx.read_u32_le().await.unwrap();
    let mut body = vec![0; size(header)];
    rx.read_exact(&mut body).await.unwrap();
    if header & PACKED == 0 {
        return body;
    }
    let length = u32::from_le_bytes(body[..4].try_into().unwrap()) as usize;
    assert!(length <= MAX);
    let mut unpacked = Vec::with_capacity(length);
    ZlibDecoder::new(&body[4..])
        .take(MAX as u64 + 1)
        .read_to_end(&mut unpacked)
        .unwrap();
    assert_eq!(unpacked.len(), length);
    unpacked
}

#[derive(Default)]
struct Applied {
    latency: Vec<f64>,
    skipped: usize,
    chunks: Vec<Vec<u8>>,
    chunks_10s: usize,
    terrain_ms: f64,
}

impl Applied {
    // A later full snapshot also confirms preceding inputs. Give those inputs
    // the later timestamp rather than removing slow observations from the sample.
    fn snapshot(&mut self, frame: &[u8], start: Instant, reliable: bool) {
        let snapshot: Value = serde_json::from_slice(frame).unwrap();
        let seq = snapshot["Snapshot"]["you"]["acknowledged"]
            .as_u64()
            .unwrap() as usize;
        let first = self.latency.len();
        if reliable {
            assert_eq!(seq, first + 1);
        } else if seq <= first {
            return;
        }
        let enemy = &snapshot["Snapshot"]["others"][0];
        std::hint::black_box((
            enemy["position"][0].as_f64().unwrap(),
            enemy["yaw"].as_f64().unwrap(),
        ));
        self.skipped += seq - first - 1;
        let now = start.elapsed();
        self.latency
            .extend((first..seq).map(|i| (now - tick(i)).as_secs_f64() * 1000.));
    }
}

async fn datagrams(client: quinn::Connection, mut rx: Rx, start: Instant) -> Applied {
    let mut state = Applied::default();
    // The final snapshot is reliable to close the measurement window.
    let last = read(&mut rx);
    tokio::pin!(last);
    loop {
        tokio::select! {
            biased;
            packet = client.read_datagram() => {
                let packet = packet.unwrap();
                state.snapshot(&read(&mut packet.as_ref()).await, start, false);
            }
            frame = &mut last => {
                state.snapshot(&frame, start, false);
                return state;
            }
        }
    }
}

async fn consume(mut rx: Rx, count: usize, start: Instant) -> Applied {
    let mut state = Applied::default();
    for _ in 0..count {
        let frame = read(&mut rx).await;
        if frame[0] == 0xff {
            state.chunks.push(frame);
            state.terrain_ms = start.elapsed().as_secs_f64() * 1000.;
            state.chunks_10s += usize::from(state.terrain_ms <= 10_000.);
        } else {
            state.snapshot(&frame, start, true);
        }
    }
    state
}

// Mirror the server's global byte bucket. A chunk can exceed a tick's
// allowance, so carry the debt forward rather than waiting for a full frame.
fn refill(credit: f64, rate: f64, elapsed: Duration) -> f64 {
    (credit + rate * elapsed.as_secs_f64()).min(rate / f64::from(HZ))
}

pub async fn run(pipes: Pipes, trace: Trace, stride: usize, budget: u32) -> Value {
    let Pipes {
        input: (mut up, mut incoming),
        play: (mut down, rx),
        terrain,
        datagrams: pair,
    } = pipes;
    let (dg_tx, dg_rx) = pair.unzip();
    let (mut bulk, rx_bulk) = terrain.unzip();
    let n = trace.inputs.len();
    let chunks = n.div_ceil(stride);
    let start = Instant::now();
    let arrived = Cell::new(0);
    let input = async {
        let mut late = 0.;
        for (i, frame) in trace.inputs.iter().enumerate() {
            sleep_until(start + tick(i)).await;
            late = f64::max(late, (start.elapsed() - tick(i)).as_secs_f64() * 1000.);
            up.write_all(frame).await.unwrap();
        }
        late
    };
    let accept = async {
        for i in 1..=n {
            let cmd: Value = serde_json::from_slice(&read(&mut incoming).await).unwrap();
            assert_eq!(cmd["Command"]["sequence"], i);
            arrived.set(i);
        }
    };
    let server = async {
        let rate = f64::from(budget);
        let mut credit = rate / f64::from(HZ);
        let mut last = start;
        let (mut sent, mut terrain, mut i) = (0, 0, 0);
        while terrain < chunks || sent < n {
            sleep_until(start + tick(i)).await;
            let now = Instant::now();
            credit = refill(credit, rate, now - last);
            last = now;
            while sent < arrived.get() {
                let frame = &trace.snapshots[sent];
                if let Some(conn) = &dg_tx
                    && sent + 1 < n
                {
                    conn.send_datagram(frame.clone().into()).unwrap();
                } else {
                    down.write_all(frame).await.unwrap();
                }
                credit -= frame.len() as f64;
                sent += 1;
            }
            if terrain < chunks && i.is_multiple_of(stride) && (budget == 0 || credit >= 1.) {
                let frame = &trace.terrain[terrain];
                bulk.as_mut()
                    .unwrap_or(&mut down)
                    .write_all(frame)
                    .await
                    .unwrap();
                credit -= frame.len() as f64;
                terrain += 1;
            }
            i += 1;
        }
    };
    let client = async {
        if let Some(other) = rx_bulk {
            let player = async {
                match dg_rx {
                    Some(conn) => datagrams(conn, rx, start).await,
                    None => consume(rx, n, start).await,
                }
            };
            let (play, land) = tokio::join!(player, consume(other, chunks, start));
            Applied {
                latency: play.latency,
                skipped: play.skipped,
                ..land
            }
        } else {
            consume(rx, n + chunks, start).await
        }
    };
    let (max_late, (), (), state) = tokio::join!(input, accept, server, client);
    assert_eq!(state.chunks.len(), chunks);
    assert_eq!(state.latency.len(), n);
    json!({
        "ack_ms": state.latency, "skipped": state.skipped, "chunks": chunks,
        "chunks_10s": state.chunks_10s, "terrain_ms": state.terrain_ms,
        "duration_ms": start.elapsed().as_secs_f64()*1000.,
        "input_slip_ms": max_late
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egress_debt_survives_ticks_but_unused_credit_is_capped() {
        let rate = 60_000.;
        let burst = refill(0., rate, Duration::from_secs(1));
        assert_eq!(burst, 2000.);
        let debt = refill(burst - 5000., rate, Duration::from_millis(40));
        assert_eq!(debt, -600.);
        assert_eq!(refill(debt, rate, Duration::from_millis(20)), 600.);
    }

    #[test]
    fn later_snapshot_confirms_missing_input_once() {
        let start = Instant::now() - Duration::from_secs(1);
        let mut state = Applied::default();
        for seq in [1, 3, 2, 3] {
            let frame = json!({"Snapshot": {
                "you": {"acknowledged": seq},
                "others": [{"position": [0], "yaw": 0}]
            }});
            state.snapshot(frame.to_string().as_bytes(), start, false);
        }
        assert_eq!(state.skipped, 1);
        assert_eq!(state.latency.len(), 3);
        let gap = state.latency[1] - state.latency[2];
        assert!((gap - 1000. / f64::from(HZ)).abs() < 0.001);
    }
}
