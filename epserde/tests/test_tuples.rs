/*
 * SPDX-FileCopyrightText: 2023 Inria
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tuple-specific tests. Round trips for small homogeneous tuples of
//! zero-copy types are in test_zero.rs.

use epserde::prelude::*;

#[macro_use]
mod common;

macro_rules! test_tuple {
    ($test_name:ident, $ty:ty, $data: expr) => {
        #[test]
        fn $test_name() -> anyhow::Result<()> {
            impl_test!([*] $ty, $data);
            Ok(())
        }
    };
}

// Tuples are supported up to arity 12
test_tuple!(
    test_tuple_arity_12,
    (i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32),
    (1_i32, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)
);

/// IS_ZERO_COPY must be forwarded from the element type, not hardcoded: if the
/// constant is false for an element type with a hand-written implementation,
/// serialization of the tuple must panic, too.
#[test]
fn test_tuple_is_zero_copy_forwarded() {
    use core::hash::Hash;
    use epserde::deser::{DeserEpsInner, DeserFullInner, HasDeserType, ReadWithPos, SliceWithPos};
    use epserde::ser::{SerInner, WriteWithNames};
    use epserde::traits::{AlignHash, CopyType, PadTo, TypeHash, Zero, ZeroCopy};

    #[derive(Copy, Clone)]
    struct Fake(#[allow(dead_code)] u8);

    impl CopyType for Fake {
        type Copy = Zero;
    }
    // SAFETY: no value of the type is serialized or deserialized
    unsafe impl ZeroCopy for Fake {
        const ANY_BITS: bool = true;
        fn is_valid_bits(_bytes: &[u8]) -> bool {
            true
        }
        const NO_PADDING_BYTES: bool = true;
        fn clear_padding_bytes(&self, _bytes: &mut [core::mem::MaybeUninit<u8>]) {}
    }
    impl TypeHash for Fake {
        fn type_hash(hasher: &mut impl core::hash::Hasher) {
            "Fake".hash(hasher);
        }
    }
    impl AlignHash for Fake {
        fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
    }
    impl PadTo for Fake {
        const PAD_TO: usize = 1;
    }
    impl SerInner for Fake {
        type SerType = Self;
        const IS_ZERO_COPY: bool = false;
        epserde::chain_constants!();
        fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> epserde::ser::Result<()> {
            Ok(())
        }
    }
    impl HasDeserType for Fake {
        type DeserType<'a> = Self;
        epserde::check_covariance!();
    }

    impl DeserFullInner for Fake {
        fn _deser_full_inner(_backend: &mut impl ReadWithPos) -> epserde::deser::Result<Self> {
            Ok(Fake(0))
        }
    }

    impl DeserEpsInner for Fake {
        const EPS_ALIGN_OF: usize = align_of::<Self>();

        fn _deser_eps_inner<'a, const CHECKED: bool>(
            _backend: &mut SliceWithPos<'a, CHECKED>,
        ) -> epserde::deser::Result<Self::DeserType<'a>> {
            Ok(Fake(0))
        }
    }

    const { assert!(!<(Fake, Fake) as SerInner>::IS_ZERO_COPY) };
    const { assert!(<(u32, u32) as SerInner>::IS_ZERO_COPY) };
}
