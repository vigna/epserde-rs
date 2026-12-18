/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// The derive does not detect references: the type has no deserialization
#[derive(Epserde)]
#[epserde(deser(full))]
struct V<'a> {
    data: &'a [u8],
}

fn full<T: DeserializeFull>() {}

fn main() {
    full::<V>();
}
