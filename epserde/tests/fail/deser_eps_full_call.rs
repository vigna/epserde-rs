/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

#[derive(Epserde)]
#[epserde(deser(eps))]
struct MapOnly<T> {
    data: T,
}

// A type deriving ε-copy deserialization only cannot be loaded by copy
fn main() {
    let _ = <MapOnly<Vec<u64>>>::deserialize_full(&mut &[][..]);
}
