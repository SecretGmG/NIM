//! Disposable second level. Probe only after a full first-level bucket
//! misses. A filter hit always requires an exact key comparison.
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;

const FILTER_WORDS: usize = 8192;

pub(super) struct Spill {
    file: File,
    records: u64,
    filter: Vec<u64>,
    reads: u64,
    writes: u64,
    hits: u64,
    failed: bool,
}

impl Spill {
    pub fn new(dir: &Path, mib: u64) -> io::Result<Mutex<Self>> {
        fs::create_dir_all(dir)?;
        let path = dir.join(format!("edge-spill-{}.tmp", std::process::id()));
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        // Private, automatically reclaimed even on SIGKILL on Unix.
        fs::remove_file(path)?;
        file.set_len(mib << 20)?;
        Ok(Mutex::new(Self {
            file,
            records: mib << 17,
            filter: vec![0; FILTER_WORDS],
            reads: 0,
            writes: 0,
            hits: 0,
            failed: false,
        }))
    }
    pub fn report(&self) {
        progress!(
            "spill {} reads {} writes {} hits",
            self.reads,
            self.writes,
            self.hits
        );
    }
    pub fn access(&mut self, key: u64, store: Option<bool>) -> Option<bool> {
        if self.failed {
            return None;
        }
        match self.transfer(key, store) {
            Ok(v) => v,
            Err(e) => {
                progress!("disabling spill after I/O error: {e}");
                self.failed = true;
                None
            }
        }
    }
    fn transfer(&mut self, key: u64, store: Option<bool>) -> io::Result<Option<bool>> {
        // Use high bits of a separate permutation to avoid aliasing RAM buckets.
        let hash = key.wrapping_mul(0xd6e8feb86659fd93);
        let bit = (hash >> 45) as usize;
        let word = &mut self.filter[bit / 64];
        let mask = 1 << (bit % 64);
        if store.is_none() && *word & mask == 0 {
            return Ok(None);
        }
        let offset = ((hash as u128 * self.records as u128) >> 64) as u64 * 8;
        self.file.seek(SeekFrom::Start(offset))?;
        if let Some(win) = store {
            self.file
                .write_all(&((key << 1) | win as u64).to_le_bytes())?;
            *word |= mask;
            self.writes += 1;
        } else {
            let mut buf = [0; 8];
            self.file.read_exact(&mut buf)?;
            self.reads += 1;
            let record = u64::from_le_bytes(buf);
            if record >> 1 == key {
                self.hits += 1;
                return Ok(Some(record & 1 != 0));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_discards_old_key_without_aliasing() {
        let mut disk = Spill::new(&std::env::temp_dir(), 1)
            .unwrap()
            .into_inner()
            .unwrap();
        disk.records = 1;
        assert_eq!(disk.access(17, None), None);
        disk.access(17, Some(false));
        assert_eq!(disk.access(17, None), Some(false));
        let high = (1 << 45) - 1;
        disk.access(high, Some(true));
        assert_eq!(disk.access(17, None), None);
        assert_eq!(disk.access(high, None), Some(true));
        assert_eq!(disk.file.metadata().unwrap().len(), 1 << 20);
    }
}
