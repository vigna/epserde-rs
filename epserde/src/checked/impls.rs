/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations of [`Checkable`] for standard types.
//!
//! Primitive types have no padding. Zero-copy values are validated in checked
//! mode by [`CopyType::is_valid_bits`], unless they accept every bit pattern,
//! and strings are checked to be valid UTF-8.
//!
//! The constants of [`Checkable`] of types with type parameters evaluate those
//! of their parameters.

use super::{Checkable, chain_assertions};
use crate::impls::iter::SerIter;
use crate::traits::{CopySelector, CopyType};
use core::hash::BuildHasherDefault;
use core::marker::PhantomData;
use core::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize, NonZeroU8,
    NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
};
use core::ops::{
    Bound, ControlFlow, Range, RangeFrom, RangeFull, RangeInclusive, RangeTo, RangeToInclusive,
};

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, rc::Rc, string::String, sync::Arc, vec::Vec};
#[cfg(feature = "std")]
use std::{rc::Rc, sync::Arc};

/// Implements Checkable for a type without padding and without sequences,
/// with the given generics, and the given value of NO_UTF8_SCAN.
macro_rules! impl_checkable_leaf {
    ($(#[$attr:meta])* [$($g:tt)*] $ty:ty, $no_utf8_scan:literal) => {
        $(#[$attr])*
        unsafe impl<$($g)*> Checkable for $ty {
            const NO_PADDING: () = ();
            const NO_BIT_SCAN: bool = true;
            const NO_UTF8_SCAN: bool = $no_utf8_scan;
            const ASSERTIONS: () = ();
        }
    };
}

macro_rules! impl_checkable {
    ($($ty:ty),*) => {$(
        impl_checkable_leaf!([] $ty, true);
    )*};
}

// No padding; booleans, characters, and nonzero integers are validated in
// checked mode, in constant time
impl_checkable!(
    isize,
    i8,
    i16,
    i32,
    i64,
    i128,
    usize,
    u8,
    u16,
    u32,
    u64,
    u128,
    f32,
    f64,
    bool,
    char,
    NonZeroIsize,
    NonZeroI8,
    NonZeroI16,
    NonZeroI32,
    NonZeroI64,
    NonZeroI128,
    NonZeroUsize,
    NonZeroU8,
    NonZeroU16,
    NonZeroU32,
    NonZeroU64,
    NonZeroU128,
    (),
    RangeFull
);

impl_checkable_leaf!([T: ?Sized] PhantomData<T>, true);

// Deprecated, but still zero-sized and serialized as nothing, as PhantomData
impl_checkable_leaf!(#[allow(deprecated)] [T] crate::PhantomDeserData<T>, true);

impl_checkable_leaf!([H] BuildHasherDefault<H>, true);

// Checked to be valid UTF-8 in checked mode, in linear time
impl_checkable_leaf!([] String, false);
impl_checkable_leaf!([] Box<str>, false);
impl_checkable_leaf!(['a] &'a str, false);

// Arrays have no padding between elements, and their elements are validated
// in time bounded by the size of the array

unsafe impl<T: Checkable, const N: usize> Checkable for [T; N] {
    const NO_PADDING: () = T::NO_PADDING;
    const ASSERTIONS: () = chain_assertions::<T>();
    const NO_BIT_SCAN: bool = T::NO_BIT_SCAN;
    const NO_UTF8_SCAN: bool = T::NO_UTF8_SCAN;
}

// Sequences

/// Returns the value of Checkable::NO_BIT_SCAN for a sequence of elements of
/// type T: zero-copy elements must accept every bit pattern; for deep-copy
/// elements, it is the constant of the elements.
const fn seq_no_bit_scan<T: CopyType + Checkable>() -> bool {
    if <T::Copy as CopySelector>::IS_ZERO_COPY {
        T::ANY_BITS
    } else {
        T::NO_BIT_SCAN
    }
}

macro_rules! impl_checkable_seq {
    ($($ty:ty),*) => {$(
        unsafe impl<T: CopyType + Checkable> Checkable for $ty {
            const NO_PADDING: () = T::NO_PADDING;
            const ASSERTIONS: () = chain_assertions::<T>();
            const NO_BIT_SCAN: bool = seq_no_bit_scan::<T>();
            const NO_UTF8_SCAN: bool = T::NO_UTF8_SCAN;
        }
    )*};
}

impl_checkable_seq!(Vec<T>, Box<[T]>, &[T], &mut [T]);

// Homogeneous tuples: if the size of the tuple is the sum of the sizes of
// its elements, there is no padding.

macro_rules! impl_checkable_tuples {
    ($($t:ident),*) => {
        unsafe impl<T: Checkable> Checkable for ($($t,)*) {
            const NO_PADDING: () = {
                let _ = T::NO_PADDING;
                assert!(
                    core::mem::size_of::<Self>()
                        == (0_usize $( + { let _ = core::stringify!($t); 1_usize } )*)
                            * core::mem::size_of::<T>(),
                    "Homogeneous tuple has padding, so it cannot be serialized by checked methods"
                );
            };
            const NO_BIT_SCAN: bool = T::NO_BIT_SCAN;
            const NO_UTF8_SCAN: bool = T::NO_UTF8_SCAN;
            const ASSERTIONS: () = chain_assertions::<T>();
        }
    };
}

macro_rules! impl_checkable_tuples_muncher {
    ($ty:ident, $($t:ident),*) => {
        impl_checkable_tuples!($ty, $($t),*);
        impl_checkable_tuples_muncher!($($t),*);
    };
    ($ty:ident) => {
        impl_checkable_tuples!($ty);
    };
}

impl_checkable_tuples_muncher!(T, T, T, T, T, T, T, T, T, T, T, T);

// Wrappers and references

macro_rules! impl_checkable_generic {
    ($($ty:ty => $($p:ident),+);* $(;)?) => {$(
        unsafe impl<$($p: Checkable),+> Checkable for $ty {
            const NO_PADDING: () = {
                $( let _ = $p::NO_PADDING; )+
            };
            const NO_BIT_SCAN: bool = true $( && $p::NO_BIT_SCAN )+;
            const NO_UTF8_SCAN: bool = true $( && $p::NO_UTF8_SCAN )+;
            const ASSERTIONS: () = {
                $( chain_assertions::<$p>(); )+
            };
        }
    )*};
}

impl_checkable_generic!(
    &T => T;
    &mut T => T;
    Box<T> => T;
    Rc<T> => T;
    Arc<T> => T;
);

// Standard library types; tags are validated

impl_checkable_generic!(
    Option<T> => T;
    Bound<T> => T;
    Result<T, E> => T, E;
    ControlFlow<B, C> => B, C;
    Range<Idx> => Idx;
    RangeFrom<Idx> => Idx;
    RangeInclusive<Idx> => Idx;
    RangeTo<Idx> => Idx;
    RangeToInclusive<Idx> => Idx;
);

// Iterators are serialized exactly as vectors (and they cannot be
// deserialized)

unsafe impl<T: CopyType + Checkable, I: ExactSizeIterator> Checkable for SerIter<T, I> {
    const NO_PADDING: () = T::NO_PADDING;
    const ASSERTIONS: () = chain_assertions::<T>();
    const NO_BIT_SCAN: bool = seq_no_bit_scan::<T>();
    const NO_UTF8_SCAN: bool = T::NO_UTF8_SCAN;
}
