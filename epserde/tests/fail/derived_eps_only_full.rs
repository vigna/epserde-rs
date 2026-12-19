/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::hash::Hash;
use epserde::deser::deser_eps_slice_zero;
use epserde::prelude::*;
use epserde::ser::WriteWithNames;

/// Supports ε-copy deserialization only: a view on a sequence of bytes.
#[derive(Debug, PartialEq, Clone, Copy)]
struct EpsOnly<'a>(&'a [u8]);

impl CopyType for EpsOnly<'_> {
    type Copy = Deep;
}

impl TypeHash for EpsOnly<'_> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "EpsOnly".hash(hasher);
    }
}

impl AlignHash for EpsOnly<'_> {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl SerInner for EpsOnly<'_> {
    type SerType = Self;
    const IS_ZERO_COPY: bool = false;
    epserde::chain_constants!(&[u8]);
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        WriteWithNames::write(backend, "0", &self.0)
    }
}

impl HasDeserType for EpsOnly<'_> {
    type DeserType<'b> = EpsOnly<'b>;
    epserde::check_covariance!();
}

impl DeserEpsInner for EpsOnly<'_> {
    const EPS_ALIGN_OF: usize = <Vec<u8>>::EPS_ALIGN_OF;
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::DeserType<'a>> {
        Ok(EpsOnly(deser_eps_slice_zero(backend)?))
    }
}

#[derive(Epserde, Debug, PartialEq, Clone)]
struct Pair<T> {
    data: T,
    len: usize,
}

// A derived type whose parameter supports ε-copy deserialization only has no
// full-copy methods

fn main() {
    let _ = <Pair<EpsOnly>>::deserialize_full(&mut &[][..]);
}
