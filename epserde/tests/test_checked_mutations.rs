/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Checked deserialization of pseudorandom mutations of a serialized instance,
//! using the code of the fuzz target in the fuzz directory (see the module
//! fuzz). This test must have the same name of the fuzz target: see
//! Cargo.toml.

#![cfg(all(feature = "checked", feature = "derive", feature = "std"))]

use anyhow::Result;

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

// The type hash and the type name in the header depend on the path of the types,
// so the inputs of the corpus, which are mutations of the serialized data,
// have the same meaning only if the path is that in the fuzz target
#[test]
fn test_fuzz_path() {
    assert_eq!(module_path!(), "checked");
}

#[test]
fn test_checked_mutations() -> Result<()> {
    // The sample (that is, the sample with no edits) deserializes
    // successfully, and it starts with the header
    assert!(fuzz::check_input(&[0])?);
    assert!(fuzz::sample_bytes().starts_with(fuzz::header()));

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let iterations = if cfg!(miri) { 3 } else { 3_000 };
    let mut successes = 0;
    for _ in 0..iterations {
        // Mostly few edits, so that many inputs are deserialized deeply
        let len = 1 + (rng.next() % 4) as usize * (1 + (rng.next() % 4) as usize);
        let mut data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if rng.next() % 8 != 0 {
            data[0] &= !1;
        }
        successes += fuzz::check_input(&data)? as usize;
    }
    // Some mutations are harmless (e.g., those on padding or on values)
    assert!(successes > 0);
    Ok(())
}

// The minimized corpus of the fuzzer, which covers all the code it reached
// (under Miri, which takes up to a minute per input, test_checked_mutations
// runs instead)
#[test]
#[cfg_attr(miri, ignore)]
fn test_checked_corpus() -> Result<()> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz/corpus");
    let mut paths = std::fs::read_dir(dir)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    paths.sort();
    assert!(!paths.is_empty());
    let mut successes = 0;
    for path in &paths {
        successes += fuzz::check_input(&std::fs::read(path)?)? as usize;
    }
    // The corpus was generated on a 64-bit platform, and the width of usize
    // is part of the serialized data
    if cfg!(target_pointer_width = "64") {
        assert!(successes > 0);
    }
    Ok(())
}
