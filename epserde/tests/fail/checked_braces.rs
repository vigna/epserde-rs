/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// The braces in the type of a field are part of the message
#[derive(Epserde)]
#[epserde(no_bit_scan)]
struct Data {
    v: Vec<[bool; { let n = 2; n + 1 }]>,
}

fn main() {}
