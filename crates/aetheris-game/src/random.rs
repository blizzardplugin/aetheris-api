//! PRNG de gameplay por thread, sem dependência adicional nem inicialização de I/O no tick.
use std::{cell::Cell, hash::BuildHasher};
thread_local! {static STATE:Cell<u64>=Cell::new(std::collections::hash_map::RandomState::new().hash_one(0u8).max(1));}
pub(crate) fn next() -> u64 {
    STATE.with(|state| {
        let mut x = state.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        state.set(x);
        x
    })
}
