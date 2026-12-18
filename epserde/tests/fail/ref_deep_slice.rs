/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A reference to a slice of deep-copy values is not supported
#[derive(Epserde)]
struct S<'a> {
    data: &'a [String],
}

fn main() {}
