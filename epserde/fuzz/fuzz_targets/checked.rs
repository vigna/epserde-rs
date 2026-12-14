/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

#![no_main]

use libfuzzer_sys::fuzz_target;

// The code is shared with the test test_checked_mutations of ε-serde
#[path = "../../tests/fuzz/mod.rs"]
mod fuzz;

fuzz_target!(|data: &[u8]| {
    if let Err(e) = fuzz::check_input(data) {
        panic!("{e}");
    }
});
