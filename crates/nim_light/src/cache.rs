//! Saving and loading the solver cache.
//!
//! The format is little endian: the magic `NIMCACH4`, the entry count as a
//! `u64`, then per entry the two words of its part's [`Fingerprint`] and its
//! nimber as a `u32`.

use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    path::Path,
};

use taking_game::{Evaluator, Fingerprint};

const MAGIC: &[u8; 8] = b"NIMCACH4";

/// Writes every cached nimber to `path`, returning the entry count.
pub fn save(evaluator: &Evaluator, path: impl AsRef<Path>) -> io::Result<usize> {
    let mut out = BufWriter::new(File::create(path)?);
    let count = write(evaluator, &mut out)?;
    out.flush()?;
    Ok(count)
}

/// Adds the nimbers saved in `path` to the cache, returning the entry count.
pub fn load(evaluator: &Evaluator, path: impl AsRef<Path>) -> io::Result<usize> {
    read(evaluator, &mut BufReader::new(File::open(path)?))
}

pub fn write(evaluator: &Evaluator, out: &mut impl Write) -> io::Result<usize> {
    let entries = evaluator.entries();
    out.write_all(MAGIC)?;
    out.write_all(&(entries.len() as u64).to_le_bytes())?;
    for (Fingerprint([a, b]), nimber) in &entries {
        out.write_all(&a.to_le_bytes())?;
        out.write_all(&b.to_le_bytes())?;
        out.write_all(&(*nimber as u32).to_le_bytes())?;
    }
    Ok(entries.len())
}

/// Reads a whole cache file before inserting anything, so a corrupt file
/// leaves the cache untouched.
pub fn read(evaluator: &Evaluator, input: &mut impl Read) -> io::Result<usize> {
    let mut magic = [0; 8];
    input.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid("not a nim_light cache file"));
    }
    let count = read_u64(input)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let key = Fingerprint([read_u64(input)?, read_u64(input)?]);
        let mut nimber = [0; 4];
        input.read_exact(&mut nimber)?;
        // The evaluator reserves u32::MAX.
        let nimber = u32::from_le_bytes(nimber);
        if nimber == u32::MAX {
            return Err(invalid("nimber out of range"));
        }
        entries.push((key, nimber as usize));
    }
    for (key, nimber) in entries {
        evaluator.insert(key, nimber);
    }
    Ok(count as usize)
}

fn read_u64(input: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use taking_game::Builder;

    #[test]
    fn round_trip() {
        let evaluator = Evaluator::with_threads(1);
        let parts = Builder::rect(3, 3).build().parts();
        let nimber = evaluator.nimber(&parts);
        let mut bytes = Vec::new();
        let saved = write(&evaluator, &mut bytes).unwrap();
        assert_eq!(saved, evaluator.stats().cached);
        assert_eq!(&bytes[..8], MAGIC);

        let restored = Evaluator::with_threads(1);
        assert_eq!(read(&restored, &mut bytes.as_slice()).unwrap(), saved);
        assert_eq!(restored.cached_nimber(&parts), Some(nimber));
        assert_eq!(restored.stats().cached, saved);
    }

    #[test]
    fn corrupt_files_are_rejected_without_side_effects() {
        let evaluator = Evaluator::with_threads(1);
        evaluator.nimber(&Builder::rect(2, 3).build().parts());
        let mut bytes = Vec::new();
        write(&evaluator, &mut bytes).unwrap();

        let fresh = Evaluator::with_threads(1);
        assert!(read(&fresh, &mut &b"NIMCACH3\0\0\0\0\0\0\0\0"[..]).is_err());
        assert!(read(&fresh, &mut &bytes[..bytes.len() - 1]).is_err());
        assert_eq!(fresh.stats().cached, 0);
    }
}
