/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations of [`Checkable`] and [`AnyBits`] for standard types.
//!
//! Primitive numeric types accept every bit pattern and have no padding.
//! Booleans, characters, and nonzero integers are [`Checkable`] because they
//! are deserialized by value and validated in checked mode, but they are not
//! [`AnyBits`]; strings are validated in checked mode.
//!
//! The constant [`Checkable::NO_PADDING`] of types with type parameters
//! evaluates those of their parameters.

use super::{AnyBits, Checkable, CheckableElem};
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

macro_rules! impl_any_bits {
    ($($ty:ty),*) => {$(
        unsafe impl Checkable for $ty {
            const NO_PADDING: () = ();
        }
        unsafe impl AnyBits for $ty {}
    )*};
}

// Every bit pattern is valid and there is no padding
impl_any_bits!(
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

unsafe impl<T: ?Sized> Checkable for PhantomData<T> {
    const NO_PADDING: () = ();
}
unsafe impl<T: ?Sized> AnyBits for PhantomData<T> {}

// Deprecated, but still zero-sized and serialized as nothing, as PhantomData

#[allow(deprecated)]
unsafe impl<T> Checkable for crate::PhantomDeserData<T> {
    const NO_PADDING: () = ();
}
#[allow(deprecated)]
unsafe impl<T> AnyBits for crate::PhantomDeserData<T> {}

macro_rules! impl_checkable {
    ($($ty:ty),*) => {$(
        unsafe impl Checkable for $ty {
            const NO_PADDING: () = ();
        }
    )*};
}

// Deserialized by value and validated in checked mode
impl_checkable!(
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
impl_checkable!(String, Box<str>, &str);

// Arrays have no padding between elements

unsafe impl<T: CopyType + CheckableElem<<T as CopyType>::Copy>, const N: usize> Checkable
    for [T; N]
{
    const NO_PADDING: () = <T as Checkable>::NO_PADDING;
}
// The bound on the copy type makes the compiler see that [T; N] is Checkable,
// as required by the supertrait, through the CheckableElem<Zero> implementation
unsafe impl<T: CopyType<Copy = Zero> + AnyBits, const N: usize> AnyBits for [T; N] {}

// Sequences

macro_rules! impl_checkable_seq {
    ($($ty:ty),*) => {$(
        unsafe impl<T: CopyType + CheckableElem<<T as CopyType>::Copy>> Checkable for $ty {
            const NO_PADDING: () = <T as Checkable>::NO_PADDING;
        }
    )*};
}

impl_checkable_seq!(Vec<T>, Box<[T]>, &[T], &mut [T]);

// Homogeneous tuples: if the size of the tuple is the sum of the sizes of
// its elements, there is no padding, and every bit pattern is valid whatever
// the order of the elements.

macro_rules! impl_checkable_tuples {
    ($($t:ident),*) => {
        unsafe impl<T: AnyBits> Checkable for ($($t,)*) {
            const NO_PADDING: () = {
                let _ = <T as Checkable>::NO_PADDING;
                assert!(
                    core::mem::size_of::<Self>()
                        == (0_usize $( + { let _ = core::stringify!($t); 1_usize } )*)
                            * core::mem::size_of::<T>(),
                    "Homogeneous tuple has padding, so it cannot be serialized by checked methods"
                );
            };
        }
        unsafe impl<T: AnyBits> AnyBits for ($($t,)*) {}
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

unsafe impl<T: CopyType + CheckableElem<<T as CopyType>::Copy>, I: ExactSizeIterator> Checkable
    for SerIter<T, I>
{
    const NO_PADDING: () = <T as Checkable>::NO_PADDING;
}

unsafe impl<H> Checkable for BuildHasherDefault<H> {
    const NO_PADDING: () = ();
}
