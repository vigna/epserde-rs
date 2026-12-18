/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde)]
#[epserde(deser(full))]
struct SeqParam<A: ZeroCopy> {
    payload: Vec<A>,
}

// A type deriving full-copy deserialization only has no deserialization type
fn main() {
    let _ = <SeqParam<u64>>::deserialize_eps(&[]);
}
