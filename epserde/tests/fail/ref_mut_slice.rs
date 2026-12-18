/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A mutable reference to a slice is not supported
#[derive(Epserde)]
struct S<'a> {
    data: &'a mut [u8],
}

fn main() {}
