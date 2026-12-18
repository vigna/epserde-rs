/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::marker::PhantomData;
use epserde::prelude::*;

// A lifetime replaced in the deserialization type cannot occur in a full-copy
// field, whose type is not modified
#[derive(Epserde)]
struct S<'a> {
    a: &'a [u8],
    #[epserde(force_full_copy)]
    b: PhantomData<&'a ()>,
}

fn main() {}
