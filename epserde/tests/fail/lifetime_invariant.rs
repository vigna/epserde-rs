/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::marker::PhantomData;
use epserde::prelude::*;

// The deserialization type must be covariant in its lifetime, which replaces
// the lifetime parameter: the compiler checks it
#[derive(Epserde)]
struct S<'a> {
    data: &'a [u8],
    marker: PhantomData<fn(&'a ()) -> &'a ()>,
}

fn main() {}
