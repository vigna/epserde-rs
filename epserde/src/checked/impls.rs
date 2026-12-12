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
//!
//! The constant [`Checked::NO_PADDING`] of types with type parameters
//! evaluates those of their parameters.

use super::{Checked, CheckedElem, CheckedZeroCopy};
use crate::impls::iter::SerIter;
use crate::traits::{CopyType, Zero};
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
        unsafe impl Checked for $ty {
            const NO_PADDING: () = ();
        }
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

unsafe impl<T: ?Sized> Checked for PhantomData<T> {
    const NO_PADDING: () = ();
}
unsafe impl<T: ?Sized> CheckedZeroCopy for PhantomData<T> {}

// Deprecated, but still zero-sized and serialized as nothing, as PhantomData

#[allow(deprecated)]
unsafe impl<T> Checked for crate::PhantomDeserData<T> {
    const NO_PADDING: () = ();
}
#[allow(deprecated)]
unsafe impl<T> CheckedZeroCopy for crate::PhantomDeserData<T> {}

macro_rules! impl_checked {
    ($($ty:ty),*) => {$(
        unsafe impl Checked for $ty {
            const NO_PADDING: () = ();
        }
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

unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>, const N: usize> Checked for [T; N] {
    const NO_PADDING: () = <T as Checked>::NO_PADDING;
}
// The bound on the copy type makes the compiler see that [T; N] is Checked,
// as required by the supertrait, through the CheckedElem<Zero> implementation
unsafe impl<T: CopyType<Copy = Zero> + CheckedZeroCopy, const N: usize> CheckedZeroCopy for [T; N] {}

// Sequences

macro_rules! impl_checked_seq {
    ($($ty:ty),*) => {$(
        unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>> Checked for $ty {
            const NO_PADDING: () = <T as Checked>::NO_PADDING;
        }
    )*};
}

impl_checked_seq!(Vec<T>, Box<[T]>, &[T], &mut [T]);

// Homogeneous tuples: if the size of the tuple is the sum of the sizes of
// its elements, there is no padding, and every bit pattern is valid whatever
// the order of the elements.

macro_rules! impl_checked_tuples {
    ($($t:ident),*) => {
        unsafe impl<T: CheckedZeroCopy> Checked for ($($t,)*) {
            const NO_PADDING: () = {
                let _ = <T as Checked>::NO_PADDING;
                assert!(
                    core::mem::size_of::<Self>()
                        == (0_usize $( + { let _ = core::stringify!($t); 1_usize } )*)
                            * core::mem::size_of::<T>(),
                    "Homogeneous tuple has padding, so it cannot be serialized by checked methods"
                );
            };
        }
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

macro_rules! impl_checked_generic {
    ($($ty:ty => $($p:ident),+);* $(;)?) => {$(
        unsafe impl<$($p: Checked),+> Checked for $ty {
            const NO_PADDING: () = {
                $( let _ = $p::NO_PADDING; )+
            };
        }
    )*};
}

impl_checked_generic!(
    &T => T;
    &mut T => T;
    Box<T> => T;
    Rc<T> => T;
    Arc<T> => T;
);

// Standard library types; tags are validated

impl_checked_generic!(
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

unsafe impl<T: CopyType + CheckedElem<<T as CopyType>::Copy>, I: ExactSizeIterator> Checked
    for SerIter<T, I>
{
    const NO_PADDING: () = <T as Checked>::NO_PADDING;
}

unsafe impl<H> Checked for BuildHasherDefault<H> {
    const NO_PADDING: () = ();
}
