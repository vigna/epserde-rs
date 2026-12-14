/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Checked deserialization of pseudorandom mutations of a serialized instance,
//! using the code of the fuzz target in the fuzz directory.

#![cfg(all(feature = "checked", feature = "derive", feature = "std"))]

use anyhow::Result;

#[path = "../fuzz/src/lib.rs"]
mod fuzz;

/// A xorshift64* generator, so that the inputs are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[test]
fn test_checked_mutations() -> Result<()> {
    // The sample and its header deserialize successfully
    assert!(fuzz::check(fuzz::sample_bytes()));
    assert!(fuzz::sample_bytes().starts_with(fuzz::header()));
    assert!(fuzz::check_input(&[0]));

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let iterations = if cfg!(miri) { 20 } else { 10_000 };
    let mut successes = 0;
    for _ in 0..iterations {
        // Mostly few edits, so that many inputs are deserialized deeply
        let len = 1 + (rng.next() % 4) as usize * (1 + (rng.next() % 4) as usize);
        let mut data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if rng.next() % 8 != 0 {
            data[0] &= !1;
        }
        successes += fuzz::check_input(&data) as usize;
    }
    // Some mutations are harmless (e.g., those on padding or on values)
    assert!(successes > 0);
    Ok(())
}
