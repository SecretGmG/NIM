//! Saving and loading the solver cache.
//!
//! The format is little endian: the magic `NIMCACH4`, the entry count as a
//! `u64`, then per entry the two words of its part's [`Fingerprint`] and its
//! nimber as a `u32`. Older evaluators use the high bit for exclusions.

use std::{
    fs::File,
    io::{self, BufReader, Read, Write},
    path::Path,
};

use taking_game::{Evaluator, Fingerprint};

use crate::file::write_atomically;

const MAGIC: &[u8; 8] = b"NIMCACH4";

/// Writes every cached nimber to `path`, returning the entry count. The
/// previous file survives a failed save.
pub fn save(evaluator: &Evaluator, path: impl AsRef<Path>) -> io::Result<usize> {
    write_atomically(path, |out| write(evaluator, out))
}

/// Adds the nimbers saved in `path` to the cache, returning the entry count.
pub fn load(evaluator: &Evaluator, path: impl AsRef<Path>) -> io::Result<usize> {
    read(evaluator, &mut BufReader::new(File::open(path)?))
}

pub fn write(evaluator: &Evaluator, out: &mut impl Write) -> io::Result<usize> {
    let entries = evaluator.entries();
    if entries.iter().any(|&(_, n)| n > i32::MAX as usize) {
        return Err(invalid("nimber out of range for NIMCACH4"));
    }
    out.write_all(MAGIC)?;
    out.write_all(&(entries.len() as u64).to_le_bytes())?;
    for (Fingerprint([a, b]), nimber) in &entries {
        out.write_all(&a.to_le_bytes())?;
        out.write_all(&b.to_le_bytes())?;
        out.write_all(&(*nimber as u32).to_le_bytes())?;
    }
    Ok(entries.len())
}

/// Reads a whole cache file before inserting anything, so a corrupt or
/// truncated file, or one with trailing data, leaves the cache untouched.
pub fn read(evaluator: &Evaluator, input: &mut impl Read) -> io::Result<usize> {
    if &bytes(input)? != MAGIC {
        return Err(invalid("not a nim_light cache file"));
    }
    let count = u64::from_le_bytes(bytes(input)?);
    let mut entries = Vec::new();
    for _ in 0..count {
        let key = Fingerprint([bytes(input)?, bytes(input)?].map(u64::from_le_bytes));
        let nimber = u32::from_le_bytes(bytes(input)?);
        if nimber > i32::MAX as u32 {
            return Err(invalid("nimber out of range"));
        }
        entries.push((key, nimber as usize));
    }
    if input.read(&mut [0])? != 0 {
        return Err(invalid("trailing data after the cache entries"));
    }
    for (key, nimber) in entries {
        evaluator.insert(key, nimber);
    }
    Ok(count as usize)
}

fn bytes<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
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

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn cannot_write_nimbers_that_old_readers_would_misinterpret() {
        for n in [1 << 31, u32::MAX as usize, 1 << 32] {
            let evaluator = Evaluator::with_threads(1);
            evaluator.insert(Fingerprint([1, 2]), n);
            let mut bytes = Vec::new();
            let err = write(&evaluator, &mut bytes).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            assert!(bytes.is_empty());
        }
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
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(read(&fresh, &mut trailing.as_slice()).is_err());
        let mut reserved = bytes.clone();
        let len = reserved.len();
        reserved[len - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read(&fresh, &mut reserved.as_slice()).is_err());
        assert_eq!(fresh.stats().cached, 0);
    }

    #[test]
    fn save_and_load_through_files() {
        let dir = crate::file::tests::TempDir::new("cache");
        let path = dir.0.join("nim_light.cache");
        let evaluator = Evaluator::with_threads(1);
        let parts = Builder::rect(2, 4).build().parts();
        let nimber = evaluator.nimber(&parts);
        let saved = save(&evaluator, &path).unwrap();

        let restored = Evaluator::with_threads(1);
        assert_eq!(load(&restored, &path).unwrap(), saved);
        assert_eq!(restored.cached_nimber(&parts), Some(nimber));
        assert!(load(&restored, dir.0.join("missing")).is_err());
    }
}
