//! Bounded length-prefixed JSON over reliable, ordered TCP. Same messages on local queues.
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::TcpStream,
};

pub const MAX_FRAME: usize = 2 * 1024 * 1024;
const MAX_QUEUED: usize = 8 * 1024 * 1024;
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
    pub fn receive<T: DeserializeOwned>(&mut self) -> io::Result<Vec<T>> {
        self.flush()?;
        let mut scratch = [0; 16384];
        // Bound work and storage even when a peer sends continuously.
        for _ in 0..128 {
            match self.socket.read(&mut scratch) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(n) => self.input.extend_from_slice(&scratch[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
            if self.input.len() > MAX_QUEUED {
                return Err(io::Error::other("Receive budget exceeded"));
            }
        }
        let mut consumed = 0;
        let mut messages = Vec::new();
        while self.input.len() - consumed >= 4 {
            let size =
                u32::from_le_bytes(self.input[consumed..consumed + 4].try_into().unwrap()) as usize;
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
            if messages.len() >= 256 {
                return Err(io::Error::other("Too many messages in one tick"));
            }
        }
        self.input.drain(..consumed);
        if self.eof && messages.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(messages)
    }
}
