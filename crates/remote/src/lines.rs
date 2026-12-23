//! Lines of JSON over a socket, with a limit and without waiting too long.
use serde_json::Value;
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Longer than anybody waits, and still a time that every system can handle.
const LONGEST: Duration = Duration::from_secs(365 * 24 * 60 * 60);
/// Systems refuse a long timeout of a socket, so a long wait has several parts.
const PART: Duration = Duration::from_secs(60);

/// The moment after this time. A plain sum can overflow.
pub fn deadline(patience: Duration) -> Instant {
    Instant::now() + patience.min(LONGEST)
}

pub struct Lines {
    stream: TcpStream,
    pub limit: usize,
    /// Read, but not yet handed out.
    buffer: Vec<u8>,
    /// How much of the buffer is known to have no end of a line.
    searched: usize,
    /// Throw away what is left of a line beyond the limit.
    skipping: bool,
}

pub enum Next {
    Line(Vec<u8>),
    /// Nothing complete arrived in time.
    Later,
    /// The line is beyond the limit. The one after it can still be read.
    TooLong,
    /// The other side is gone. A line without an end is dropped.
    End,
}

impl Lines {
    /// `patience` bounds how long one write may stand still.
    pub fn new(stream: TcpStream, limit: usize, patience: Duration) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(patience))?;
        Ok(Self { stream, limit, buffer: Vec::new(), searched: 0, skipping: false })
    }

    /// Write one line and return its size. Beyond the limit that the other side
    /// has for a line, nothing is written.
    pub fn send(&mut self, value: &Value, limit: usize) -> io::Result<usize> {
        let line = format!("{value}\n");
        let size = line.len() - 1;
        if size <= limit {
            self.stream.write_all(line.as_bytes())?;
        }
        Ok(size)
    }

    /// The next line, waiting at most `patience` for its end.
    pub fn next(&mut self, patience: Duration) -> io::Result<Next> {
        let until = deadline(patience);
        let mut left = patience;
        loop {
            if let Some(next) = self.take() {
                return Ok(next);
            }
            // Zero would mean to wait forever.
            self.stream.set_read_timeout(Some(left.clamp(Duration::from_millis(1), PART)))?;
            match self.fill() {
                Ok(0) => return Ok(Next::End),
                Ok(_) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => return Err(e),
            }
            left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(self.take().unwrap_or(Next::Later));
            }
        }
    }

    /// Whether the other side is gone. Does not wait. What it still sent stays
    /// readable. One that sends more than the limit ahead counts as gone: its
    /// end could not be seen behind so much input.
    #[cfg(feature = "server")]
    pub fn ended(&mut self) -> bool {
        if self.stream.set_nonblocking(true).is_err() {
            return true;
        }
        let ended = loop {
            if self.buffer.len() > self.limit {
                break true;
            }
            match self.fill() {
                Ok(0) => break true,
                Ok(_) => {}
                Err(e) => break e.kind() != ErrorKind::WouldBlock,
            }
        };
        self.stream.set_nonblocking(false).is_err() || ended
    }

    fn fill(&mut self) -> io::Result<usize> {
        let mut chunk = [0; 1 << 14];
        loop {
            match self.stream.read(&mut chunk) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
                Ok(size) => {
                    self.buffer.extend(&chunk[..size]);
                    return Ok(size);
                }
            }
        }
    }

    fn take(&mut self) -> Option<Next> {
        loop {
            let end = self.buffer[self.searched..].iter().position(|byte| *byte == b'\n').map(|at| self.searched + at);
            let Some(end) = end else {
                self.searched = self.buffer.len();
                if self.skipping || self.searched > self.limit {
                    self.buffer.clear();
                    self.searched = 0;
                    return (!std::mem::replace(&mut self.skipping, true)).then_some(Next::TooLong);
                }
                return None;
            };
            let mut line: Vec<u8> = self.buffer.drain(..=end).collect();
            self.searched = 0;
            if std::mem::take(&mut self.skipping) {
                continue;
            }
            line.pop();
            return Some(if line.len() > self.limit { Next::TooLong } else { Next::Line(line) });
        }
    }
}
