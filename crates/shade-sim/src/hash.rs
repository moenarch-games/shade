//! The state hash, on the owner's hash kernels.

use hash_kernels::splitmix64;

pub(crate) struct Hasher(u64);

impl Hasher {
    pub fn new() -> Self {
        Self(0)
    }

    pub fn word(&mut self, value: u64) {
        self.0 = splitmix64(self.0 ^ value);
    }

    pub fn finish(self) -> u64 {
        self.0
    }
}

/// Scatters a number.
pub(crate) fn mix(value: u64) -> u64 {
    splitmix64(value)
}
