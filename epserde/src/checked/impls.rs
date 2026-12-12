/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations of [`Checked`] and [`CheckedZeroCopy`] for standard types.
//!
//! Primitive numeric types accept every bit pattern and have no padding.
//! Booleans, characters, and nonzero integers are [`Checked`] because they
//! are deserialized by value and validated in checked mode, but they are not
//! [`CheckedZeroCopy`]; strings are validated in checked mode.

use super::{Checked, CheckedElem, CheckedZeroCopy};
use crate::traits::CopyType;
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

macro_rules! impl_checked_zero_copy {
    ($($ty:ty),*) => {$(
        unsafe impl Checked for $ty {}
        unsafe impl CheckedZeroCopy for $ty {}
    )*};
}

// Every bit pattern is valid and there is no padding
impl_checked_zero_copy!(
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
    (),
    RangeFull
);

unsafe impl<T: ?Sized> Checked for PhantomData<T> {}
unsafe impl<T: ?Sized> CheckedZeroCopy for PhantomData<T> {}

macro_rules! impl_checked {
    ($($ty:ty),*) => {$(
        unsafe impl Checked for $ty {}
    )*};
}

// Deserialized by value and validated in checked mode
impl_checked!(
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
    NonZeroU128
);

// Validated in checked mode
impl_checked!(String, Box<str>, &str);

// Arrays have no padding between elements

unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>, const N: usize> Checked for [T; N] {}
unsafe impl<T: CheckedZeroCopy, const N: usize> CheckedZeroCopy for [T; N] {}

// Sequences

unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>> Checked for Vec<T> {}
unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>> Checked for Box<[T]> {}
unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>> Checked for &[T] {}
unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>> Checked for &mut [T] {}

// Homogeneous tuples: the (de)serialization methods assert at compile time
// that the size of the tuple is the sum of the sizes of its elements, so
// there is no padding, and every bit pattern is valid whatever the order of
// the elements.

macro_rules! impl_checked_tuples {
    ($($t:ident),*) => {
        unsafe impl<T: CheckedZeroCopy> Checked for ($($t,)*) {}
        unsafe impl<T: CheckedZeroCopy> CheckedZeroCopy for ($($t,)*) {}
    };
}

macro_rules! impl_checked_tuples_muncher {
    ($ty:ident, $($t:ident),*) => {
        impl_checked_tuples!($ty, $($t),*);
        impl_checked_tuples_muncher!($($t),*);
    };
    ($ty:ident) => {
        impl_checked_tuples!($ty);
    };
}

impl_checked_tuples_muncher!(T, T, T, T, T, T, T, T, T, T, T, T);

// Wrappers and references

unsafe impl<T: Checked> Checked for &T {}
unsafe impl<T: Checked> Checked for &mut T {}
unsafe impl<T: Checked> Checked for Box<T> {}
unsafe impl<T: Checked> Checked for Rc<T> {}
unsafe impl<T: Checked> Checked for Arc<T> {}

// Standard library types; tags are validated

unsafe impl<T: Checked> Checked for Option<T> {}
unsafe impl<T: Checked> Checked for Bound<T> {}
unsafe impl<T: Checked, E: Checked> Checked for Result<T, E> {}
unsafe impl<B: Checked, C: Checked> Checked for ControlFlow<B, C> {}
unsafe impl<Idx: Checked> Checked for Range<Idx> {}
unsafe impl<Idx: Checked> Checked for RangeFrom<Idx> {}
unsafe impl<Idx: Checked> Checked for RangeInclusive<Idx> {}
unsafe impl<Idx: Checked> Checked for RangeTo<Idx> {}
unsafe impl<Idx: Checked> Checked for RangeToInclusive<Idx> {}
unsafe impl<H> Checked for BuildHasherDefault<H> {}
