//! Bounded length-prefixed JSON over reliable, ordered TCP. Same messages on local queues.
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::TcpStream,
};

pub const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_QUEUED: usize = 8 * 1024 * 1024;
const MESSAGES_PER_POLL: usize = 256;
#[cfg(target_os = "linux")]
const TCP_UNSENT_LIMIT: libc::c_uint = 32 * 1024;

#[cfg(target_os = "linux")]
fn limit_tcp_unsent(socket: &TcpStream) -> io::Result<()> {
    use std::os::fd::AsRawFd;

    let limit = TCP_UNSENT_LIMIT;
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
    socket: TcpStream,
    input: Vec<u8>,
    output: VecDeque<Vec<u8>>,
    offset: usize,
    queued: usize,
    eof: bool,
}

impl Wire {
    pub fn new(socket: TcpStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        socket.set_nodelay(true)?;
        #[cfg(target_os = "linux")]
        limit_tcp_unsent(&socket)?;
        Ok(Self {
            socket,
            input: Vec::new(),
            output: VecDeque::new(),
            offset: 0,
            queued: 0,
            eof: false,
        })
    }
    pub fn send<T: Serialize>(&mut self, value: &T) -> io::Result<()> {
        let body = serde_json::to_vec(value)?;
        if body.len() > MAX_FRAME || self.queued + body.len() + 4 > MAX_QUEUED {
            return Err(io::Error::other("Network send budget exceeded"));
        }
        let mut frame = (body.len() as u32).to_le_bytes().to_vec();
        frame.extend(body);
        self.queued += frame.len();
        self.output.push_back(frame);
        self.flush()
    }
    pub fn flush(&mut self) -> io::Result<()> {
        while let Some(frame) = self.output.front() {
            match self.socket.write(&frame[self.offset..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    self.offset += n;
                    self.queued -= n;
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
    pub fn backlogged(&self) -> bool {
        !self.output.is_empty()
    }
    #[cfg(feature = "client")]
    pub fn peer_addr(&self) -> io::Result<std::net::SocketAddr> {
        self.socket.peer_addr()
    }
    pub fn receive<T: DeserializeOwned>(&mut self) -> io::Result<Vec<T>> {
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
                Ok(n) => self.input.extend_from_slice(&scratch[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        let mut consumed = 0;
        let mut messages = Vec::new();
        while let Some(header) = self.input[consumed..].first_chunk::<4>() {
            let size = u32::from_le_bytes(*header) as usize;
            if size == 0 || size > MAX_FRAME {
                return Err(io::Error::other("Invalid frame length"));
            }
            if self.input.len() - consumed < size + 4 {
                break;
            }
            messages.push(serde_json::from_slice(
                &self.input[consumed + 4..consumed + 4 + size],
            )?);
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
}
