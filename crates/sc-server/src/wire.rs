//! Bounded length-prefixed JSON over TCP with optional downstream compression.
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::TcpStream,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_WIRE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traffic {
    pub id: u64,
    pub received: u64,
    pub sent: u64,
}

pub const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_QUEUED: usize = 8 * 1024 * 1024;
const MESSAGES_PER_POLL: usize = 256;
const COMPRESSED_FRAME: u32 = 1 << 31;
const MIN_COMPRESS_SIZE: usize = 256;
const MIN_COMPRESS_SAVINGS: usize = 32;
const TCP_UNSENT_LIMIT: usize = 12 * 1024;
const TCP_TERRAIN_UNSENT_LIMIT: usize = 4 * 1024;

#[cfg(target_os = "linux")]
fn limit_tcp_unsent(socket: &TcpStream) -> io::Result<()> {
    use std::os::fd::AsRawFd;

    let limit = TCP_UNSENT_LIMIT as libc::c_uint;
    // The live socket and the integer value remain valid for this call.
    let result = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::IPPROTO_TCP,
            libc::TCP_NOTSENT_LOWAT,
            std::ptr::from_ref(&limit).cast(),
            std::mem::size_of_val(&limit) as libc::socklen_t,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ENOPROTOOPT) {
        return Ok(());
    }
    Err(error)
}

pub struct Wire {
    id: u64,
    socket: TcpStream,
    input: Vec<u8>,
    output: VecDeque<Vec<u8>>,
    offset: usize,
    queued: usize,
    bytes_received: u64,
    bytes_sent: u64,
    eof: bool,
    compress_output: bool,
    allow_compressed_input: bool,
}

impl Wire {
    pub fn new(socket: TcpStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        socket.set_nodelay(true)?;
        #[cfg(target_os = "linux")]
        limit_tcp_unsent(&socket)?;
        Ok(Self {
            id: NEXT_WIRE_ID.fetch_add(1, Ordering::Relaxed),
            socket,
            input: Vec::new(),
            output: VecDeque::new(),
            offset: 0,
            queued: 0,
            bytes_received: 0,
            bytes_sent: 0,
            eof: false,
            compress_output: false,
            allow_compressed_input: false,
        })
    }
    pub fn compress_output(&mut self) {
        self.compress_output = true;
    }
    pub fn allow_compressed_input(&mut self) {
        self.allow_compressed_input = true;
    }
    pub fn send<T: Serialize>(&mut self, value: &T) -> io::Result<()> {
        self.send_frame(value).map(|_| ())
    }
    pub fn send_frame<T: Serialize>(&mut self, value: &T) -> io::Result<usize> {
        let mut frame = vec![0; 4];
        serde_json::to_writer(&mut frame, value)?;
        self.queue_frame(frame)
    }
    pub fn send_server(&mut self, m: &sc_world::protocol::ServerMessage) -> io::Result<usize> {
        let mut frame = vec![0; 4];
        sc_world::terrain_wire::write_message(&mut frame, m)?;
        self.queue_frame(frame)
    }
    fn queue_frame(&mut self, mut frame: Vec<u8>) -> io::Result<usize> {
        let body_len = frame.len() - 4;
        if body_len > MAX_FRAME {
            return Err(io::Error::other("Network send budget exceeded"));
        }
        frame[..4].copy_from_slice(&(body_len as u32).to_le_bytes());
        if self.compress_output && body_len >= MIN_COMPRESS_SIZE {
            let mut prefix = vec![0; 4];
            prefix.extend((body_len as u32).to_le_bytes());
            let mut encoder = ZlibEncoder::new(prefix, Compression::fast());
            encoder.write_all(&frame[4..])?;
            let compressed = encoder.finish()?;
            if compressed.len() + MIN_COMPRESS_SAVINGS <= frame.len() {
                frame = compressed;
                let header = ((frame.len() - 4) as u32 | COMPRESSED_FRAME).to_le_bytes();
                frame[..4].copy_from_slice(&header);
            }
        }
        let len = frame.len();
        if self.queued + len > MAX_QUEUED {
            return Err(io::Error::other("Network send budget exceeded"));
        }
        self.queued += len;
        self.output.push_back(frame);
        self.flush()?;
        Ok(len)
    }
    pub fn flush(&mut self) -> io::Result<()> {
        while let Some(frame) = self.output.front() {
            match self.socket.write(&frame[self.offset..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    self.offset += n;
                    self.queued -= n;
                    self.bytes_sent = self.bytes_sent.saturating_add(n as u64);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
            if self.offset == frame.len() {
                self.output.pop_front();
                self.offset = 0;
            }
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    fn kernel_unsent(&self) -> usize {
        use std::os::fd::AsRawFd;

        let mut unsent: libc::c_int = 0;
        // The live socket and integer out-parameter remain valid for this ioctl.
        let result =
            unsafe { libc::ioctl(self.socket.as_raw_fd(), libc::SIOCOUTQNSD as _, &mut unsent) };
        if result == 0 && unsent > 0 {
            unsent as usize
        } else {
            0
        }
    }
    #[cfg(not(target_os = "linux"))]
    fn kernel_unsent(&self) -> usize {
        0
    }
    pub fn backlogged(&self) -> bool {
        !self.output.is_empty() || self.kernel_unsent() >= TCP_UNSENT_LIMIT
    }
    pub fn terrain_backlogged(&self) -> bool {
        !self.output.is_empty() || self.kernel_unsent() >= TCP_TERRAIN_UNSENT_LIMIT
    }
    pub fn peer_addr(&self) -> io::Result<std::net::SocketAddr> {
        self.socket.peer_addr()
    }
    pub fn traffic(&self) -> Traffic {
        Traffic {
            id: self.id,
            received: self.bytes_received,
            sent: self.bytes_sent,
        }
    }
    pub fn receive<T: DeserializeOwned>(&mut self) -> io::Result<Vec<T>> {
        self.receive_with(|body| Ok(serde_json::from_slice(body)?))
    }
    pub fn receive_server(&mut self) -> io::Result<Vec<sc_world::protocol::ServerMessage>> {
        self.receive_with(sc_world::terrain_wire::read_message)
    }
    fn receive_with<T>(&mut self, decode: impl Fn(&[u8]) -> io::Result<T>) -> io::Result<Vec<T>> {
        self.flush()?;
        let mut scratch = [0; 16384];
        // Bound work and storage even when a peer sends continuously.
        for _ in 0..128 {
            let room = (MAX_QUEUED - self.input.len()).min(scratch.len());
            if room == 0 || self.eof {
                break;
            }
            match self.socket.read(&mut scratch[..room]) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(n) => {
                    self.bytes_received = self.bytes_received.saturating_add(n as u64);
                    self.input.extend_from_slice(&scratch[..n]);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        let mut consumed = 0;
        let mut decoded_bytes = 0;
        let mut messages = Vec::new();
        while let Some(header) = self.input[consumed..].first_chunk::<4>() {
            let header = u32::from_le_bytes(*header);
            let compressed = header & COMPRESSED_FRAME != 0;
            if compressed && !self.allow_compressed_input {
                return Err(io::Error::other("Unexpected compressed frame"));
            }
            let size = (header & !COMPRESSED_FRAME) as usize;
            if size == 0 || size > MAX_FRAME {
                return Err(io::Error::other("Invalid frame length"));
            }
            if self.input.len() - consumed < size + 4 {
                break;
            }
            let body = &self.input[consumed + 4..consumed + 4 + size];
            let decoded_size = if compressed {
                let Some(length) = body.first_chunk::<4>() else {
                    return Err(io::Error::other("Invalid compressed frame length"));
                };
                let decoded_size = u32::from_le_bytes(*length) as usize;
                if !(1..=MAX_FRAME).contains(&decoded_size) {
                    return Err(io::Error::other("Invalid compressed frame length"));
                }
                decoded_size
            } else {
                size
            };
            if decoded_bytes + decoded_size > MAX_QUEUED {
                break;
            }
            let message = if compressed {
                let mut decoder = Decompress::new(true);
                let mut decoded = vec![0; decoded_size + 1];
                let compressed_body = &body[4..];
                let status = decoder
                    .decompress(compressed_body, &mut decoded, FlushDecompress::Finish)
                    .map_err(io::Error::other)?;
                if status != Status::StreamEnd
                    || decoder.total_in() != compressed_body.len() as u64
                    || decoder.total_out() != decoded_size as u64
                {
                    return Err(io::Error::other("Invalid compressed frame"));
                }
                decode(&decoded[..decoded_size])?
            } else {
                decode(body)?
            };
            messages.push(message);
            decoded_bytes += decoded_size;
            consumed += size + 4;
            if messages.len() == MESSAGES_PER_POLL {
                break;
            }
        }
        self.input.drain(..consumed);
        if self.eof && messages.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(messages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::TcpListener,
        time::{Duration, Instant},
    };

    fn pair() -> (TcpStream, Wire) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (socket, _) = listener.accept().unwrap();
        (peer, Wire::new(socket).unwrap())
    }

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut result = (body.len() as u32).to_le_bytes().to_vec();
        result.extend_from_slice(body);
        result
    }

    fn receive(wire: &mut Wire) -> io::Result<Vec<serde_json::Value>> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let messages = wire.receive()?;
            if !messages.is_empty() {
                return Ok(messages);
            }
            assert!(Instant::now() < deadline, "loopback receive timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn binary_terrain_and_json_share_compressed_stream() {
        use sc_world::{
            horizon::{Cover, Sample, Samples, Tile, TileKey},
            protocol::{ChunkData, ServerMessage::*},
            terrain::Chunk as TerrainChunk,
            terrain_wire::*,
        };
        let (socket, mut rx) = pair();
        let mut tx = Wire::new(socket).unwrap();
        tx.compress_output();
        rx.allow_compressed_input();
        let mut chunk = TerrainChunk::empty();
        chunk.set_value(2, 8000, 3, 7 | (42 << 14));
        let key = [-2, 7];
        let snow = Sample {
            height: 72,
            block_value: 8,
            climate: 0x9c,
            cover: Cover::Snow,
        };
        let mut samples = Samples::default();
        samples.insert(
            3,
            snow.climate,
            &[(70, snow), (0, Sample { height: 23, ..snow })],
        );
        for i in 0..256 {
            if i != 3 {
                samples.insert(i, 0, &[]);
            }
        }
        for m in [
            Chunk(ChunkData {
                key,
                revision: 9,
                data: encode_chunk(&chunk),
            }),
            Saved { tick: 13 },
            ChunkDelta {
                key,
                base_revision: 9,
                revision: 10,
                edits: vec![(1, 2)],
            },
            HorizonTile(
                Tile {
                    key: TileKey::at(bevy::math::IVec2::ZERO, 8),
                    revision: 11,
                    samples: samples.clone(),
                }
                .into(),
            ),
        ] {
            tx.send_server(&m).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut messages = Vec::new();
        while messages.len() < 4 {
            assert!(Instant::now() < deadline);
            tx.flush().unwrap();
            messages.extend(rx.receive_server().unwrap());
        }
        let [
            Chunk(c),
            Saved { tick: 13 },
            ChunkDelta { edits, .. },
            HorizonTile(tile),
        ] = messages.as_slice()
        else {
            panic!()
        };
        assert_eq!(
            decode_chunk(&c.data).unwrap().value(2, 8000, 3),
            7 | (42 << 14)
        );
        assert_eq!(edits, &[(1, 2)]);
        assert_eq!(tile.samples, samples);
    }

    #[test]
    fn wire_preserves_partial_headers_bodies_and_coalesced_frames_before_eof() {
        let (mut peer, mut wire) = pair();
        let first = frame(br#"{"value":1}"#);
        // No partial length or JSON body may be decoded prematurely.
        for byte in &first[..first.len() - 1] {
            peer.write_all(&[*byte]).unwrap();
            assert!(wire.receive::<serde_json::Value>().unwrap().is_empty());
        }
        let mut tail = vec![first[first.len() - 1]];
        tail.extend(frame(br#"[2,3]"#));
        peer.write_all(&tail).unwrap();
        peer.shutdown(std::net::Shutdown::Write).unwrap();
        let mut messages = receive(&mut wire).unwrap();
        while messages.len() < 2 {
            messages.extend(receive(&mut wire).unwrap());
        }
        assert_eq!(
            messages,
            [serde_json::json!({"value":1}), serde_json::json!([2, 3])]
        );
        assert_eq!(
            receive(&mut wire).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn a_large_batch_is_drained_over_multiple_polls_in_order() {
        let (mut peer, mut wire) = pair();
        let values: Vec<_> = (0..600).map(serde_json::Value::from).collect();
        let mut packet = Vec::new();
        for value in &values {
            packet.extend(frame(&serde_json::to_vec(value).unwrap()));
        }
        peer.write_all(&packet).unwrap();
        peer.shutdown(std::net::Shutdown::Write).unwrap();
        let mut received = Vec::new();
        while received.len() < values.len() {
            let batch = receive(&mut wire).unwrap();
            assert!(batch.len() <= MESSAGES_PER_POLL);
            received.extend(batch);
        }
        assert_eq!(received, values);
        assert_eq!(
            receive(&mut wire).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn negotiated_compression_preserves_order_and_keeps_small_frames_plain() {
        let (mut peer, mut sender) = pair();
        let large = "chunk".repeat(1000);
        assert!(!sender.backlogged());
        assert!(!sender.terrain_backlogged());
        sender.compress_output();
        let large_bytes = sender.send_frame(&large).unwrap();
        let small_bytes = sender.send_frame(&18).unwrap();

        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut header = [0; 4];
        peer.read_exact(&mut header).unwrap();
        let length = u32::from_le_bytes(header);
        assert_ne!(length & COMPRESSED_FRAME, 0);
        let mut packed = vec![0; (length & !COMPRESSED_FRAME) as usize];
        peer.read_exact(&mut packed).unwrap();
        assert!(packed.len() < large.len() / 4);
        assert_eq!(large_bytes, 4 + packed.len());
        peer.read_exact(&mut header).unwrap();
        assert_eq!(u32::from_le_bytes(header), 2);
        let mut small = [0; 2];
        peer.read_exact(&mut small).unwrap();
        assert_eq!(small_bytes, 6);

        let (mut peer, mut receiver) = pair();
        receiver.allow_compressed_input();
        let mut batch = length.to_le_bytes().to_vec();
        batch.extend(&packed);
        batch.extend(frame(&small));
        peer.write_all(&batch).unwrap();
        let mut messages = receive(&mut receiver).unwrap();
        if messages.len() == 1 {
            messages.extend(receive(&mut receiver).unwrap());
        }
        assert_eq!(messages, [serde_json::json!(large), serde_json::json!(18)]);

        let (mut peer, mut receiver) = pair();
        peer.write_all(&batch).unwrap();
        assert!(receive(&mut receiver).is_err());
    }

    #[test]
    fn compressed_frames_require_a_complete_stream_with_the_declared_size() {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(b"[42]").unwrap();
        let compressed = encoder.finish().unwrap();
        let mut trailing = compressed.clone();
        trailing.push(0);
        for (decoded_len, body) in [
            (MAX_FRAME + 1, compressed.as_slice()),
            (3, compressed.as_slice()),
            (5, compressed.as_slice()),
            (4, &compressed[..compressed.len() - 1]),
            (4, trailing.as_slice()),
        ] {
            let (mut peer, mut receiver) = pair();
            receiver.allow_compressed_input();
            let header = (body.len() as u32 + 4) | COMPRESSED_FRAME;
            let mut packet = header.to_le_bytes().to_vec();
            packet.extend((decoded_len as u32).to_le_bytes());
            packet.extend(body);
            peer.write_all(&packet).unwrap();
            assert!(receive(&mut receiver).is_err());
        }
    }

    #[test]
    fn wire_rejects_invalid_lengths_and_malformed_json() {
        for packet in [
            0_u32.to_le_bytes().to_vec(),
            ((MAX_FRAME + 1) as u32).to_le_bytes().to_vec(),
            frame(b"{"),
        ] {
            let (mut peer, mut wire) = pair();
            peer.write_all(&packet).unwrap();
            assert!(receive(&mut wire).is_err());
        }
    }

    #[test]
    fn traffic_counts_actual_wire_bytes_sent_and_received() {
        let (peer, mut tx) = pair();
        let mut rx = Wire::new(peer).unwrap();
        tx.compress_output();
        rx.allow_compressed_input();
        assert_ne!(tx.traffic().id, rx.traffic().id);

        let small = serde_json::json!({"ok": 1});
        let large = serde_json::json!({"blob": "a".repeat(2048)});
        let sent_small = tx.send_frame(&small).unwrap();
        let sent_large = tx.send_frame(&large).unwrap();
        tx.flush().unwrap();
        let total = (sent_small + sent_large) as u64;
        assert_eq!((tx.traffic().received, tx.traffic().sent), (0, total));

        let mut messages = receive(&mut rx).unwrap();
        if messages.len() == 1 {
            messages.extend(receive(&mut rx).unwrap());
        }
        assert_eq!(messages, [small, large]);
        assert_eq!((rx.traffic().received, rx.traffic().sent), (total, 0));
    }
}
