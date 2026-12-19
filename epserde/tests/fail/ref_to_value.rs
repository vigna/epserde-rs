/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A reference to a primitive value is not supported, as primitive values are
// serialized without padding
#[derive(Epserde)]
struct S<'a> {
    data: &'a u64,
}

fn main() {}
