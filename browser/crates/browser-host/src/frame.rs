//! Native messaging framing: each message is a 32-bit length in native
//! byte order, then that many bytes of UTF-8 JSON. The browser takes at
//! most 1 MB from a host; we take no more than that either.

use std::io::{self, Read, Write};

pub const MAX: usize = 1024 * 1024;

/// The next message; None at the end of the stream (the browser closed
/// the port).
pub fn read(r: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u32::from_ne_bytes(len) as usize;
    if n > MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut buf = vec![0; n];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

pub fn write(w: &mut impl Write, msg: &[u8]) -> io::Result<()> {
    if msg.len() > MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    w.write_all(&(msg.len() as u32).to_ne_bytes())?;
    w.write_all(msg)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_limits() {
        let mut buf = Vec::new();
        write(&mut buf, b"{\"a\":1}").unwrap();
        write(&mut buf, b"{}").unwrap();
        let mut r = &buf[..];
        assert_eq!(read(&mut r).unwrap().unwrap(), b"{\"a\":1}");
        assert_eq!(read(&mut r).unwrap().unwrap(), b"{}");
        assert!(read(&mut r).unwrap().is_none(), "end of stream");
        let big = ((MAX + 1) as u32).to_ne_bytes();
        assert!(read(&mut &big[..]).is_err());
        assert!(write(&mut Vec::new(), &vec![b' '; MAX + 1]).is_err());
        let cut = [7u8, 0, 0, 0, b'{'];
        assert!(read(&mut &cut[..]).is_err(), "a cut message is an error");
    }
}
