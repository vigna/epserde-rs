/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::hash::Hash;
use epserde::prelude::*;
use epserde::ser::WriteWithNames;

/// Supports full-copy deserialization only: it has no deserialization type.
#[derive(Debug, PartialEq, Clone)]
struct FullOnly(Vec<u8>);

unsafe impl CopyType for FullOnly {
    type Copy = Deep;
}

impl TypeHash for FullOnly {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "FullOnly".hash(hasher);
    }
}

impl AlignHash for FullOnly {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl SerInner for FullOnly {
    type SerType = Self;
    const IS_ZERO_COPY: bool = false;
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        unsafe { WriteWithNames::write(backend, "0", &self.0) }
    }
}

impl DeserFullInner for FullOnly {
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(FullOnly(unsafe { <Vec<u8>>::_deser_full_inner(backend)? }))
    }
}

// SAFETY: serialization writes a vector of bytes, and full-copy
// deserialization reads a vector of bytes, which accepts every bit pattern
unsafe impl Checkable for FullOnly {
    epserde::checkable_constants!(Vec<u8>);
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Pair<T> {
    data: T,
    len: usize,
}

// A derived type whose parameter supports full-copy deserialization only has
// no ε-copy methods

fn main() {
    let _ = <Pair<FullOnly>>::deserialize_eps_checked(&[]);
}
