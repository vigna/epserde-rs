/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// A misspelled option of chain_constants! is an error, and not an option
// silently ignored

use epserde::prelude::*;
use epserde::ser::{self, WriteWithNames};

struct Name(Vec<u8>);

impl SerInner for Name {
    type SerType = Self;
    epserde::chain_constants!(Vec<u8>; no_utf8_scn = false);

    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        backend.write("0", &self.0)
    }
}

fn main() {}
