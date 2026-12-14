/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// A type not supported by ε-serde as the element type of a vector
struct Foo(u32);

#[derive(Epserde)]
struct Holder {
    v: Vec<Foo>,
}

fn main() {}
