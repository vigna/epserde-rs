/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for tuples.
//!
//! We only support tuples of up to 12 elements of the same [`ZeroCopy`] type.
//! There is no `repr(C)` for tuples, so we [cannot guarantee that the storage
//! order of the fields is well-defined], albeit we assume that it is
//! for homogeneous tuples. That the elements of a homogeneous tuple fill it
//! without padding, which serialization and validation rely upon, is checked
//! at compile time.
//!
//! To circumvent this problem (or to be 100% sure that the order is
//! well-defined even in the homogeneous case) you can define a tuple newtype
//! with a `repr(C)` attribute.
//!
//! We also provide a [`TypeHash`] implementation for tuples of up to 12
//! elements to help with the idiom `PhantomData<(T1, T2, …)>`.
//!
//! [cannot guarantee that the storage order of the fields is well-defined]: https://doc.rust-lang.org/reference/type-layout.html#the-rust-representation

use crate::check_covariance;
use crate::prelude::*;
use core::hash::Hash;
use deser::*;
use ser::*;

macro_rules! impl_type_hash {
    ($($t:ident),*) => {
        impl<$($t: TypeHash,)*> TypeHash for ($($t,)*)
        {

            fn type_hash(
                hasher: &mut impl core::hash::Hasher,
            ) {
                "(".hash(hasher);
                $(
                    <$t>::type_hash(hasher);
                )*
                ")".hash(hasher);
            }
        }
    }
}

/// Asserts that the homogeneous tuple type `Tuple`, with `len` elements of
/// type `T`, has size `len` times the size of `T`, so that its elements tile it
/// at multiples of the size of `T`, and it has no padding beyond that of `T`.
///
/// The layout of tuples is not guaranteed by the language, but current
/// compilers satisfy the assumption: the assertion is evaluated, at compile
/// time, wherever ε-serde relies on it.
pub(crate) const fn assert_homogeneous_layout<Tuple, T>(len: usize) {
    assert!(
        core::mem::size_of::<Tuple>() == len * core::mem::size_of::<T>(),
        "epserde: homogeneous tuple layout assumption violated by this compiler"
    );
}

macro_rules! impl_tuples {
    ($($t:ident),*) => {
        unsafe impl<T: ZeroCopy> CopyType for ($($t,)*)  {
            type Copy = Zero;
            const ANY_BITS: bool = T::ANY_BITS;

            // A sequence of tuples is a sequence of elements, which depends
            // on the layout of the tuple, which is checked here, as this
            // method is called also when the tuple is the element of a
            // sequence or the field of a structure
            #[inline(always)]
            fn is_valid_bits(bytes: &[u8]) -> bool {
                const { assert_homogeneous_layout::<Self, T>([$(::core::stringify!($t)),*].len()) };
                T::is_valid_bits(bytes)
            }

            const NO_PADDING: bool = T::NO_PADDING;
            const __PADDING_KINDS: usize = ser::helpers::padding_kinds_of_elements::<T>();

            #[inline]
            fn clear_padding(&self, bytes: &mut [core::mem::MaybeUninit<u8>]) {
                const LEN: usize = [$(::core::stringify!($t)),*].len();
                const { assert_homogeneous_layout::<Self, T>(LEN) };
                // SAFETY: the elements of the tuple tile it, as asserted above
                let elements = unsafe {
                    core::slice::from_raw_parts(self as *const Self as *const T, LEN)
                };
                ser::helpers::clear_elements(elements, bytes);
            }

            fn __clear_padding_of_kind(_kind: usize, bytes: &mut [core::mem::MaybeUninit<u8>]) {
                const { assert_homogeneous_layout::<Self, T>([$(::core::stringify!($t)),*].len()) };
                ser::helpers::clear_elements_of_single_kind::<T>(bytes);
            }
        }

        impl<T: AlignHash> AlignHash for ($($t,)*)
        {
            fn align_hash(
                hasher: &mut impl core::hash::Hasher,
                offset_of: &mut usize,
            ) {
                $(
                    <$t>::align_hash(hasher, offset_of);
                )*
            }
        }

        impl<T: PadTo> PadTo for ($($t,)*)
        {
            fn pad_to() -> usize {
                let mut pad_to = 0;
                $(if pad_to < <$t>::pad_to() {
                    pad_to = <$t>::pad_to();
                })*
                pad_to
            }
        }

        impl<T: ZeroCopy> SerInner for ($($t,)*) {
            type SerType = Self;
            // Forwarded, not hardcoded: if the constant is false for an element
            // type with a hand-written implementation, serialization of the
            // tuple panics, too (see check_zero_copy).
            const IS_ZERO_COPY: bool = T::IS_ZERO_COPY;

            #[inline(always)]
            unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                const { assert_homogeneous_layout::<Self, T>([$(::core::stringify!($t)),*].len()) };
                unsafe { ser_zero(backend, self) }
            }
        }

        impl<T: ZeroCopy> DeserInner for ($($t,)*) {
            check_covariance!();
            type DeserType<'a> = &'a ($($t,)*);
            #[inline(always)]
            fn eps_align_of() -> usize {
                align_of::<Self>().max(Self::pad_to())
            }

            unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
                const { assert_homogeneous_layout::<Self, T>([$(::core::stringify!($t)),*].len()) };
                unsafe { deser_full_zero::<($($t,)*)>(backend) }
            }

            unsafe fn _deser_eps_inner<'a>(
                backend: &mut SliceWithPos<'a>,
                ) -> deser::Result<Self::DeserType<'a>> {
                const { assert_homogeneous_layout::<Self, T>([$(::core::stringify!($t)),*].len()) };
                unsafe { deser_eps_zero::<($($t,)*)>(backend) }
            }
        }
    };
}

macro_rules! impl_tuples_muncher {
    ($ty:ident, $($t:ident),*) => {
        impl_tuples!($ty, $($t),*);
        impl_tuples_muncher!($($t),*);
    };
    ($ty:ident) => {
        impl_tuples!($ty);
    };
    () => {};
}

impl_tuples_muncher!(T, T, T, T, T, T, T, T, T, T, T, T);

macro_rules! impl_type_hash_muncher {
    ($ty:ident, $($t:ident),*) => {
        impl_type_hash!($ty, $($t),*);
        impl_type_hash_muncher!($($t),*);
    };
    ($ty:ident) => {
        impl_type_hash!($ty);
    };
    () => {};
}

impl_type_hash_muncher!(T0, T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11);
