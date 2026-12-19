/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A reference to a deep-copy value is not supported, as the serialized data does
// not contain the value
#[derive(Epserde)]
struct S<'a> {
    data: &'a String,
}

fn main() {}
