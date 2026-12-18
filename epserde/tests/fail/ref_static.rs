/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// The lifetime of a reference must be a parameter of the type
#[derive(Epserde)]
struct S {
    data: &'static [u8],
}

fn main() {}
