/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// The attributes are checked at the field, also by cargo check, on the
// types mentioning the lifetime parameters of the type
#[derive(Epserde)]
#[epserde(no_bit_scan, no_utf8_scan)]
struct View<'a> {
    flags: &'a [bool],
    name: &'a str,
    data: &'a [u8],
}

fn main() {}
