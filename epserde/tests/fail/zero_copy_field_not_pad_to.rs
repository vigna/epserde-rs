/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// Options are deep-copy, even if they contain a zero-copy value, so they cannot
// be fields of a zero-copy type
#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Holder {
    v: Option<u32>,
}

fn main() {}
