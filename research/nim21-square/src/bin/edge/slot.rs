// The bucket address is part of the exact key. Shrinking the old
// 16-bit table without widening each tag would cause false hits.
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering::Relaxed};

pub(super) trait Slot: Default + Send + Sync {
    const MAGIC: &'static [u8; 8];
    const WAYS: usize;
    const WIN: u32;
    const WIDTH: usize = size_of::<Self>();
    fn address(hash: u64, buckets: usize) -> (usize, u32);
    fn read(&self) -> u32;
    fn write(&self, value: u32);
}

impl Slot for AtomicU16 {
    const MAGIC: &'static [u8; 8] = b"NIM79C01";
    const WAYS: usize = 6;
    const WIN: u32 = 1 << 15;
    fn address(hash: u64, buckets: usize) -> (usize, u32) {
        debug_assert_eq!(buckets, 1 << 30);
        ((hash >> 15) as usize, hash as u32 & (Self::WIN - 1))
    }
    fn read(&self) -> u32 {
        self.load(Relaxed).into()
    }
    fn write(&self, value: u32) {
        self.store(value as u16, Relaxed);
    }
}

impl Slot for AtomicU32 {
    const MAGIC: &'static [u8; 8] = b"NIM79C02";
    const WAYS: usize = 4;
    const WIN: u32 = 1 << 31;
    fn address(hash: u64, buckets: usize) -> (usize, u32) {
        // At least 2^16 buckets even at 1 MiB, so the quotient fits in 29 bits.
        let buckets = buckets as u64;
        let hash = hash ^ (hash >> 23);
        ((hash % buckets) as usize, (hash / buckets) as u32)
    }
    fn read(&self) -> u32 {
        self.load(Relaxed)
    }
    fn write(&self, value: u32) {
        self.store(value, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_recover_all_key_bits() {
        for hash in [0, 1, 32767, 32768, 65536, (1 << 45) - 1] {
            let (index, tag) = AtomicU16::address(hash, 1 << 30);
            assert_eq!(((index as u64) << 15) | tag as u64, hash);
            for mib in [1, 3, 512, 12287] {
                let buckets = mib << 16;
                let (index, tag) = AtomicU32::address(hash, buckets);
                assert!(index < buckets && tag < AtomicU32::WIN);
                let mixed = (tag as u64) * buckets as u64 + index as u64;
                assert_eq!(mixed ^ (mixed >> 23), hash);
            }
        }
    }
}
