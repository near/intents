use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Semi-sequential nonce generation algorithm optimized for storage usage
/// in case of multiple concurrent **non-coordinated** clients sign messages
/// for the same wallet contract instance. This algorithm withstands signers
/// restarts and allows more signers to join silently while keeping collision
/// probability relatively low.
///
/// Unfortunately, [`.next()`](Self::next) needs a mutable reference and can't
/// achieve the same using only atomics because of the partial CAS operation
/// required when randomizing high 27 bits. See [`crate::RequestMessage::nonce`].
///
/// As a result, `ConcurrentNonces` doesn't implement [`Clone`](Clone). Clonable
/// same-account signers are recommended to wrap it in `Arc<Mutex<_>>` instead of
/// re-creating it every time, so that at least signers in the same process draw
/// nonces from a single shared pool.
#[derive(Debug)]
pub struct ConcurrentNonces(AtomicU64);

impl ConcurrentNonces {
    #[inline]
    pub fn new() -> Self {
        Self(AtomicU64::new(rand::random::<u32>().into()))
    }

    /// Get the next semi-sequential nonce ready to use.
    #[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
    pub fn next(&self) -> u32 {
        const SLOT_BITS: u32 = u32::BITS.ilog2();
        // 000000000000000000000000000.11111
        const SLOT_MASK: u32 = (1 << SLOT_BITS) - 1;
        // 00000.111111111111111111111111111
        const BUCKET_MASK: u32 = u32::MAX >> SLOT_BITS;
        // 00000000000000000000000000000001.00000000000000000000000000000000
        const TICKET_STEP: u64 = 1 << 32;

        // state: [ ticket: high 32 bits ][ seed: low 32 bits ]
        let state = self.0.fetch_add(TICKET_STEP, Relaxed);
        let ticket = (state >> 32) as u32;
        let seed = state as u32;

        // ticket: [ group: high 27 bits ][ slot: low 5 bits ]
        let group = ticket >> SLOT_BITS;
        let slot = ticket & SLOT_MASK;

        // bucket = (group * stride + seed) % 2^27
        // * rotate by 13 (or any number in [6, 27]), so that five high bits
        //   survive the modulo 2^27
        // * set the least bit to 1: an odd stride makes this a bijection modulo 2^27
        let stride = seed.rotate_left(13) | 1;
        let bucket = group.wrapping_mul(stride).wrapping_add(seed) & BUCKET_MASK;

        (bucket << SLOT_BITS) | slot
    }

    pub fn reseed(&self) {
        // install the new seed and reset the ticket in one atomic store
        self.0.store(rand::random::<u32>().into(), Relaxed);
    }
}

impl Iterator for ConcurrentNonces {
    type Item = u32;

    /// Always returns the next nonce ready to use.
    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        Some(Self::next(self))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use defuse_wallet::{State, Timestamp};

    use super::*;

    #[test]
    fn zba() {
        const ZBA_TIMEOUT: Duration = Duration::from_mins(15); // 15m
        const MAX_SIZE: usize = 770 - 100 - 40 - 64;

        const PUBLIC_KEY: [u8; 64] = [0u8; 64];

        let ns = ConcurrentNonces::new();

        for _ in 0..1000 {
            let mut state = State::new(PUBLIC_KEY).timeout(ZBA_TIMEOUT);
            let created_at = Timestamp::now() - Duration::from_mins(1);

            // 1 tx/s
            for _ in 0..=ZBA_TIMEOUT.as_secs() {
                while state
                    .nonces
                    .commit(ns.next(), created_at, ZBA_TIMEOUT)
                    .is_err()
                {
                    ns.reseed();
                }
            }

            let serialized_len = borsh::to_vec(&state).unwrap().len();
            assert!(
                serialized_len <= MAX_SIZE,
                "state would not fit into ZBA limits: {serialized_len} bytes",
            );
        }
    }
}
