// a song downloaded into memory a chunk at a time and read by the decoder as it arrives, an aac song is a few megabytes

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Bytes {
    data: Vec<u8>,
    // the whole file's size, once the first answer says it
    total: Option<u64>,
    done: bool,
    failed: bool,
}

#[derive(Default)]
pub struct StreamBuffer {
    bytes: Mutex<Bytes>,
    arrived: Condvar,
}

impl StreamBuffer {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_total(&self, total: u64) {
        if let Ok(mut b) = self.bytes.lock() {
            b.total = Some(total);
            b.data.reserve(total as usize);
        }
        self.arrived.notify_all();
    }

    pub fn push(&self, chunk: &[u8]) {
        if let Ok(mut b) = self.bytes.lock() {
            b.data.extend_from_slice(chunk);
        }
        self.arrived.notify_all();
    }

    pub fn finish(&self, ok: bool) {
        if let Ok(mut b) = self.bytes.lock() {
            b.done = true;
            b.failed = !ok;
        }
        self.arrived.notify_all();
    }

    pub fn failed(&self) -> bool {
        self.bytes.lock().map(|b| b.failed).unwrap_or(true)
    }

    // enough of the song is here to start it without waiting on the network
    pub fn has_enough(&self, bytes: usize) -> bool {
        self.bytes.lock().map(|b| b.done && !b.failed || b.data.len() >= bytes).unwrap_or(false)
    }

    // how far the download got, so a dropped connection can pick up from there
    pub fn len(&self) -> u64 {
        self.bytes.lock().map(|b| b.data.len() as u64).unwrap_or(0)
    }
}

// the decoder's view of the buffer, reads wait for bytes that haven't arrived yet
pub struct Reader {
    buffer: Arc<StreamBuffer>,
    pos: u64,
}

impl Reader {
    pub fn new(buffer: Arc<StreamBuffer>) -> Self {
        Self { buffer, pos: 0 }
    }

    fn total(&self) -> Option<u64> {
        let mut b = self.buffer.bytes.lock().ok()?;
        while b.total.is_none() && !b.done {
            b = self.buffer.arrived.wait_timeout(b, Duration::from_millis(200)).ok()?.0;
        }
        b.total.or(Some(b.data.len() as u64))
    }
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut b = self.buffer.bytes.lock().map_err(|_| io::Error::other("the download stopped"))?;
        loop {
            let have = b.data.len() as u64;
            if self.pos < have {
                let start = self.pos as usize;
                let n = out.len().min(b.data.len() - start);
                out[..n].copy_from_slice(&b.data[start..start + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            if b.failed {
                return Err(io::Error::other("the download failed"));
            }
            if b.done {
                return Ok(0);
            }
            b = self.buffer.arrived.wait_timeout(b, Duration::from_millis(200)).map_err(|_| io::Error::other("the download stopped"))?.0;
        }
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => self.total().ok_or_else(|| io::Error::other("the song's size isn't known"))? as i64 + d,
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

impl symphonia::core::io::MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.total()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wait_for_bytes_still_on_their_way() {
        let buffer = StreamBuffer::new();
        buffer.set_total(6);
        buffer.push(b"abc");
        let feeder = buffer.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            feeder.push(b"def");
            feeder.finish(true);
        });
        let mut reader = Reader::new(buffer);
        let mut all = Vec::new();
        reader.read_to_end(&mut all).unwrap();
        t.join().unwrap();
        assert_eq!(all, b"abcdef");
        assert_eq!(reader.seek(SeekFrom::End(-2)).unwrap(), 4);
    }
}
