//! The slot address is part of the key. Preserve it even for empty slots.
//! Never load a partial or incompatible checkpoint as a completed save.
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering::Relaxed};
use std::time::Instant;

// Change the version if the rank, permutation, layout or game rules change.
const MAGIC: &[u8; 8] = b"NIM79C01";
const BLOCK: usize = 64;
const BUFFER: usize = 4 << 20;

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn encode(mut out: impl Write, slots: &[AtomicU16], recovered: bool) -> io::Result<()> {
    let mut hash = blake3::Hasher::new();
    let mut data = Vec::with_capacity(BUFFER + 2 * BLOCK + 8);
    data.extend_from_slice(MAGIC);
    data.extend_from_slice(&(slots.len() as u64).to_le_bytes());
    data.push(u8::from(recovered));
    for block in slots.chunks(BLOCK) {
        // Load each atomic exactly once. Entries are independent exact
        // results, so a snapshot during search can safely miss later writes.
        let offset = data.len();
        data.extend_from_slice(&[0; 8]);
        let mut mask = 0u64;
        for (i, x) in block.iter().enumerate() {
            let v = x.load(Relaxed);
            if v != 0 {
                mask |= 1 << i;
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        data[offset..offset + 8].copy_from_slice(&mask.to_le_bytes());
        if data.len() >= BUFFER {
            hash.update(&data);
            out.write_all(&data)?;
            data.clear();
        }
    }
    hash.update(&data);
    out.write_all(&data)?;
    out.write_all(hash.finalize().as_bytes())?;
    out.flush()
}

// The caller must discard the table on any error.
fn decode(mut input: impl Read, slots: &mut [AtomicU16]) -> io::Result<bool> {
    let mut header = [0; 17];
    input.read_exact(&mut header)?;
    if &header[..8] != MAGIC
        || header[8..16] != (slots.len() as u64).to_le_bytes()
        || header[16] > 1
    {
        return Err(invalid("incompatible edge checkpoint"));
    }
    let mut hash = blake3::Hasher::new();
    hash.update(&header);
    let mut buf = [0; 8 + 2 * BLOCK];
    let mut data = Vec::with_capacity(BUFFER + buf.len());
    for block in slots.chunks_mut(BLOCK) {
        input.read_exact(&mut buf[..8])?;
        let mut mask = u64::from_le_bytes(buf[..8].try_into().unwrap());
        if block.len() < 64 && mask >> block.len() != 0 {
            return Err(invalid("invalid slot mask"));
        }
        let end = 8 + 2 * (mask.count_ones() as usize);
        input.read_exact(&mut buf[8..end])?;
        data.extend_from_slice(&buf[..end]);
        if data.len() >= BUFFER {
            hash.update(&data);
            data.clear();
        }
        for pair in buf[8..end].as_chunks::<2>().0 {
            let i = mask.trailing_zeros() as usize;
            *block[i].get_mut() = u16::from_le_bytes(*pair);
            mask &= mask - 1;
        }
    }
    hash.update(&data);
    let mut checksum = [0; 32];
    input.read_exact(&mut checksum)?;
    if hash.finalize().as_bytes() != &checksum || input.read(&mut buf[..1])? != 0 {
        return Err(invalid("corrupt edge checkpoint"));
    }
    Ok(header[16] == 1)
}

pub(super) struct Checkpoint {
    path: PathBuf,
    _lock: File,
}
impl Checkpoint {
    pub(super) fn open(path: PathBuf) -> io::Result<Self> {
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_added_extension("lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        Ok(Self { path, _lock: lock })
    }
    pub(super) fn load(&self, slots: &mut [AtomicU16]) -> io::Result<Option<bool>> {
        let f = match File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let start = Instant::now();
        let flag = decode(BufReader::with_capacity(BUFFER, f), slots)?;
        progress!(
            "verified {} in {:.1}s",
            self.path.display(),
            start.elapsed().as_secs_f64()
        );
        Ok(Some(flag))
    }
    pub(super) fn save(&self, slots: &[AtomicU16], recovered: bool) -> io::Result<()> {
        let start = Instant::now();
        progress!("saving {} ...", self.path.display());
        let tmp = self
            .path
            .with_added_extension(format!("tmp.{}", std::process::id()));
        let file = File::create_new(&tmp)?;
        let result = (|| {
            encode(BufWriter::new(&file), slots, recovered)?;
            file.sync_all()?;
            fs::rename(&tmp, &self.path)?;
            #[cfg(unix)]
            File::open(
                self.path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )?
            .sync_all()?;
            progress!(
                "saved {} ({} bytes) in {:.1}s",
                self.path.display(),
                file.metadata()?.len(),
                start.elapsed().as_secs_f64()
            );
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

// Explicit recovery only. There is no checksum in the interrupted
// little-endian raw dump. Never clear its provenance on a later save.
pub(super) fn recover(path: &Path, slots: &mut [AtomicU16]) -> io::Result<()> {
    let mut f = File::open(path)?;
    let len = usize::try_from(f.metadata()?.len()).map_err(|_| invalid("raw prefix too long"))?;
    if len == 0 || len > 2 * slots.len() || len % 2 != 0 {
        return Err(invalid("invalid raw prefix length"));
    }
    let mut buf = vec![0u8; BUFFER];
    for chunk in slots[..len / 2].chunks_mut(BUFFER / 2) {
        let bytes = &mut buf[..chunk.len() * 2];
        f.read_exact(bytes)?;
        for (slot, b) in chunk.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *slot.get_mut() = u16::from_le_bytes(*b);
        }
    }
    progress!("imported {len} bytes from {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restores_sparse_addresses_and_provenance() {
        let slots: Vec<_> = (0..135).map(|_| AtomicU16::new(0)).collect();
        for i in [0, 5, 63, 64, 134] {
            slots[i].store(65535 - i as u16, Relaxed);
        }
        let mut bytes = Vec::new();
        encode(&mut bytes, &slots, true).unwrap();
        let blank = || (0..135).map(|_| AtomicU16::new(0)).collect::<Vec<_>>();
        let mut copy = blank();
        assert!(decode(&bytes[..], &mut copy).unwrap());
        assert!(
            copy.iter()
                .zip(&slots)
                .all(|(a, b)| a.load(Relaxed) == b.load(Relaxed))
        );
        assert!(decode(&bytes[..bytes.len() - 1], &mut blank()).is_err());
        assert!(decode(&bytes[..], &mut blank()[1..]).is_err());
        bytes[25] ^= 1;
        assert!(decode(&bytes[..], &mut blank()).is_err());
    }
}
