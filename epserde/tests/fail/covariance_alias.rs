/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// As covariance_projection.rs, but the projection is in the type of an ε-copy
// field: the type of the field in the deserialization type must be the
// deserialization type of the field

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

type Alias<T> = <T as HasAssoc>::Assoc;

#[derive(Epserde)]
#[epserde(bound(
    ser = "T: HasAssoc<Assoc = Box<u64>>, <T as epserde::ser::SerInner>::SerType: HasAssoc<Assoc = u64>",
    deser = "T: HasAssoc<Assoc = Box<u64>>, for<'b> <T as HasDeserType>::DeserType<'b>: HasBar<'b>"
))]
struct S<T: HasAssoc> {
    t: T,
    g: Alias<T>,
}

fn main() {}
