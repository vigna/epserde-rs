/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde)]
struct View<'a> {
    data: &'a [u8],
    name: &'a str,
    len: usize,
}

fn full<T: DeserializeFull>() {}

// A type with fields that are references supports ε-copy deserialization only
fn main() {
    full::<View>();
}
