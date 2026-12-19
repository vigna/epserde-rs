/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// The value of type T::Assoc of the field g would be coerced to the type of the
// field in the deserialization type, which depends on the lifetime and is not
// covariant in it: the type of a full-copy field must be the same in the
// deserialization type

trait Bar<'x> {
    fn put(&self, s: &'x str);
}

impl<'x> Bar<'x> for u64 {
    fn put(&self, _: &'x str) {}
}

trait HasAssoc {
    type Assoc;
}

trait HasBar<'b>: HasAssoc<Assoc = Box<dyn Bar<'b> + 'b>> {}

#[derive(Epserde)]
#[epserde(bound(
    deser = "T: HasAssoc<Assoc = Box<u64>>, for<'b> <T as HasDeserType>::DeserType<'b>: HasBar<'b>"
))]
struct S<T: HasAssoc> {
    t: T,
    g: T::Assoc,
}

fn main() {}
