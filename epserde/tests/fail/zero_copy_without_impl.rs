/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use core::hash::Hash;
use epserde::deser::SliceWithPos;
use epserde::prelude::*;
use epserde::traits::Zero;
use epserde::ser::WriteWithNames;

// Declaring a type zero-copy has no effect without the unsafe implementation
// of ZeroCopy, by which all code handling zero-copy data is bounded
#[derive(Clone, Copy)]
#[repr(C)]
struct Claimed(u32);

impl CopyType for Claimed {
    type Copy = Zero;
}

impl TypeHash for Claimed {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "Claimed".hash(hasher);
    }
}

impl AlignHash for Claimed {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl PadTo for Claimed {
    const PAD_TO: usize = 4;
}

impl SerInner for Claimed {
    type SerType = Self;
    const IS_ZERO_COPY: bool = true;
    epserde::chain_constants!();

    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        backend.write("0", &self.0)
    }
}

impl Deser for Claimed {
    type Type<'a> = &'a Self;
    epserde::check_covariance!();
}

impl DeserFullInner for Claimed {
    fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
        Ok(Claimed(u32::_deser_full_inner(backend)?))
    }
}

impl DeserEpsInner for Claimed {
    const EPS_ALIGN_OF: usize = 4;

    fn _deser_eps_inner<'a, const CHECKED: bool>(
        _backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::Type<'a>> {
        Ok(&Claimed(0))
    }
}

fn full<T: DeserializeFull>() {}

fn main() {
    full::<Vec<Claimed>>();
}
