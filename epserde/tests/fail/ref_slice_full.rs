/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A reference to a slice supports ε-copy deserialization only
fn main() {
    let _ = <&[u8]>::deserialize_full(&mut &[][..]);
}
