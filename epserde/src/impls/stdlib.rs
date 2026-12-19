/*
 * SPDX-FileCopyrightText: 2023 Tommaso Fontana
 * SPDX-FileCopyrightText: 2025 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for ranges, [`Bound`], [`ControlFlow`], [`Result`], and
//! [`BuildHasherDefault`].
//!
//! Note that none of these types is zero-copy, except for [`RangeFull`], which
//! is empty, because they are not `repr(C)`.

use ser::WriteWithNames;

use super::prim::{impl_enum, impl_unit_ser_des};
use crate::prelude::*;
use core::hash::{BuildHasherDefault, Hash};
use core::ops::{
    Bound, ControlFlow, Range, RangeBounds, RangeFrom, RangeFull, RangeInclusive, RangeTo,
    RangeToInclusive,
};

#[cfg(feature = "std")]
use std::hash::DefaultHasher;

// This implementation makes it possible to serialize
// PhantomData<DefaultHasher>.
#[cfg(feature = "std")]
impl TypeHash for DefaultHasher {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "std::hash::DefaultHasher".hash(hasher);
    }
}

// Deep, not Zero: BuildHasherDefault is not Copy, so it cannot implement
// ZeroCopy, and with Copy = Zero it would not implement DeepCopy either, making
// sequences such as Vec<BuildHasherDefault<H>> impossible to (de)serialize.
impl<H> CopyType for BuildHasherDefault<H> {
    type Copy = Deep;
}

impl<H> PadTo for BuildHasherDefault<H> {
    const PAD_TO: usize = 0;
}

impl<H: TypeHash> TypeHash for BuildHasherDefault<H> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "core::hash::BuildHasherDefault".hash(hasher);
        H::type_hash(hasher);
    }
}

impl<H> AlignHash for BuildHasherDefault<H> {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl_unit_ser_des!([H] BuildHasherDefault<H>, BuildHasherDefault::default(), false);

/// Implements the traits of ε-serde for a range type, which is deep-copy.
///
/// The arguments are the type, the fields that are serialized, with the
/// expressions returning a reference to them, the expression building the range
/// from the fields, and, optionally, a check to be performed before
/// serialization.
macro_rules! impl_range {
    ($ty:ident, |$range:ident| { $($field:ident: $get:expr),+ }, $new:expr $(, $check:expr)?) => {
        impl<Idx> CopyType for $ty<Idx> {
            type Copy = Deep;
        }

        impl<Idx: TypeHash> TypeHash for $ty<Idx> {
            fn type_hash(hasher: &mut impl core::hash::Hasher) {
                stringify!(core::ops::$ty).hash(hasher);
                Idx::type_hash(hasher);
            }
        }

        impl<Idx: AlignHash> AlignHash for $ty<Idx> {
            fn align_hash(hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {
                // Only the serialized fields contribute to the hash
                for _ in [$(stringify!($field)),+] {
                    Idx::align_hash(hasher, &mut 0);
                }
            }
        }

        impl<Idx: SerInner> SerInner for $ty<Idx> {
            type SerType = $ty<Idx::SerType>;
            const IS_ZERO_COPY: bool = false;
            crate::chain_constants!(Idx);

            #[inline(always)]
            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                let $range = self;
                $($check?;)?
                $(backend.write(stringify!($field), $get)?;)+
                Ok(())
            }
        }

        impl<Idx: HasDeserType> HasDeserType for $ty<Idx> {
            type DeserType<'a> = $ty<DeserType<'a, Idx>>;
            // SAFETY: ranges are covariant in Idx, and Idx::DeserType is
            // covariant (enforced by Idx's own __check_covariance).
            crate::unsafe_assume_covariance!(Idx);
        }

        impl<Idx: DeserFullInner> DeserFullInner for $ty<Idx> {
            #[inline(always)]
            fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
                $(let $field = Idx::_deser_full_inner(backend)?;)+
                Ok($new)
            }
        }

        impl<Idx: DeserEpsInner> DeserEpsInner for $ty<Idx> {
            const EPS_ALIGN_OF: usize = Idx::EPS_ALIGN_OF;

            #[inline(always)]
            fn _deser_eps_inner<'a, const CHECKED: bool>(
                backend: &mut SliceWithPos<'a, CHECKED>,
            ) -> deser::Result<Self::DeserType<'a>> {
                $(let $field = Idx::_deser_eps_inner(backend)?;)+
                Ok($new)
            }
        }
    };
}

impl_range!(Range, |range| { start: &range.start, end: &range.end }, start..end);
impl_range!(RangeFrom, |range| { start: &range.start }, start..);
impl_range!(RangeTo, |range| { end: &range.end }, ..end);
impl_range!(RangeToInclusive, |range| { end: &range.end }, ..=end);
impl_range!(
    RangeInclusive,
    |range| { start: range.start(), end: range.end() },
    start..=end,
    // An exhausted range reports its end bound as excluded, but
    // deserialization can only reconstruct non-exhausted ranges. Thus, the
    // exhausted flag never reaches the stream.
    match range.end_bound() {
        Bound::Excluded(_) => Err(ser::Error::ExhaustedRange),
        _ => Ok(()),
    }
);

// RangeFull is a zero-sized type, so it is always zero-copy.

impl CopyType for RangeFull {
    type Copy = Zero;
}

// SAFETY: the type is zero-sized
unsafe impl ZeroCopy for RangeFull {
    crate::traits::copy_type::any_bits!();
    crate::traits::copy_type::no_padding_bytes!();
}

impl TypeHash for RangeFull {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        stringify!(core::ops::RangeFull).hash(hasher);
    }
}

impl AlignHash for RangeFull {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl PadTo for RangeFull {
    const PAD_TO: usize = 0;
}

impl_unit_ser_des!([] RangeFull, RangeFull, true);

impl_enum!(Bound<T>, stringify!(core::ops::Bound), {
    0_u8 => Unbounded,
    1_u8 => Included(val: T),
    2_u8 => Excluded(val: T),
});

impl_enum!(ControlFlow<B, C>, stringify!(core::ops::ControlFlow), {
    0_u8 => Break(val: B),
    1_u8 => Continue(val: C),
});

impl_enum!(Result<T, E>, "core::result::Result", {
    0_u8 => Ok(val: T),
    1_u8 => Err(val: E),
});
