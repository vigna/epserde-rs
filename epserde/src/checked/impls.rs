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

use super::Checkable;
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

macro_rules! impl_checkable {
    ($($ty:ty),*) => {$(
        unsafe impl Checkable for $ty {
            const NO_PADDING: () = ();
            const NO_BIT_SCAN: () = ();
            const NO_UTF8_SCAN: () = ();
        }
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

unsafe impl<T: ?Sized> Checkable for PhantomData<T> {
    const NO_PADDING: () = ();
    const NO_BIT_SCAN: () = ();
    const NO_UTF8_SCAN: () = ();
}

// Deprecated, but still zero-sized and serialized as nothing, as PhantomData
#[allow(deprecated)]
unsafe impl<T> Checkable for crate::PhantomDeserData<T> {
    const NO_PADDING: () = ();
    const NO_BIT_SCAN: () = ();
    const NO_UTF8_SCAN: () = ();
}

// Checked to be valid UTF-8 in checked mode, in linear time

macro_rules! impl_checkable_str {
    ($($ty:ty),*) => {$(
        unsafe impl Checkable for $ty {
            const NO_PADDING: () = ();
            const NO_BIT_SCAN: () = ();
            const NO_UTF8_SCAN: () = panic!(
                "Checked deserialization checks that strings are valid UTF-8, in time linear in their length"
            );
        }
    )*};
}

impl_checkable_str!(String, Box<str>, &str);

// Arrays have no padding between elements, and their elements are validated
// in time bounded by the size of the array

unsafe impl<T: Checkable, const N: usize> Checkable for [T; N] {
    const NO_PADDING: () = T::NO_PADDING;
    const NO_BIT_SCAN: () = T::NO_BIT_SCAN;
    const NO_UTF8_SCAN: () = T::NO_UTF8_SCAN;
}

// Sequences

/// The value of Checkable::NO_BIT_SCAN for a sequence of elements of type T:
/// zero-copy elements must accept every bit pattern; for deep-copy elements,
/// the constant of the elements is evaluated (if T is zero-copy, its constant
/// is trivial).
macro_rules! seq_no_bit_scan {
    () => {{
        assert!(
            !<T::Copy as CopySelector>::IS_ZERO_COPY || T::ANY_BITS,
            "Checked deserialization validates the elements of a sequence, in time linear in its length, as their zero-copy type has invalid bit patterns"
        );
        T::NO_BIT_SCAN
    }};
}

macro_rules! impl_checkable_seq {
    ($($ty:ty),*) => {$(
        unsafe impl<T: CopyType + Checkable> Checkable for $ty {
            const NO_PADDING: () = T::NO_PADDING;
            const NO_BIT_SCAN: () = seq_no_bit_scan!();
            const NO_UTF8_SCAN: () = T::NO_UTF8_SCAN;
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
            const NO_BIT_SCAN: () = T::NO_BIT_SCAN;
            const NO_UTF8_SCAN: () = T::NO_UTF8_SCAN;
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
            const NO_BIT_SCAN: () = {
                $( let _ = $p::NO_BIT_SCAN; )+
            };
            const NO_UTF8_SCAN: () = {
                $( let _ = $p::NO_UTF8_SCAN; )+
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
    const NO_BIT_SCAN: () = seq_no_bit_scan!();
    const NO_UTF8_SCAN: () = T::NO_UTF8_SCAN;
}

unsafe impl<H> Checkable for BuildHasherDefault<H> {
    const NO_PADDING: () = ();
    const NO_BIT_SCAN: () = ();
    const NO_UTF8_SCAN: () = ();
}
