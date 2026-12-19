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

/// A homogeneous tuple.
///
/// The layout of tuples is not guaranteed by the language, but current
/// compilers satisfy the assumption that the elements of a homogeneous tuple
/// tile it: evaluating [`ASSERT_LAYOUT`], at compile time, wherever ε-serde
/// relies on the assumption guarantees that it holds.
///
/// [`ASSERT_LAYOUT`]: HomogeneousTuple::ASSERT_LAYOUT
pub(crate) trait HomogeneousTuple: Sized {
    /// The type of the elements.
    type Element;
    /// The number of elements.
    const LEN: usize;
    /// Asserts that the size of the tuple is [`LEN`] times the size of
    /// [`Element`], so that the elements tile the tuple at multiples of their
    /// size, and the tuple has no padding beyond that of its elements.
    ///
    /// [`LEN`]: HomogeneousTuple::LEN
    /// [`Element`]: HomogeneousTuple::Element
    const ASSERT_LAYOUT: () = assert!(
        size_of::<Self>() == Self::LEN * size_of::<Self::Element>(),
        "epserde: homogeneous tuple layout assumption violated by this compiler"
    );
}

macro_rules! impl_tuples {
    ($($t:ident),*) => {
        impl<T> HomogeneousTuple for ($($t,)*) {
            type Element = T;
            const LEN: usize = [$(::core::stringify!($t)),*].len();
        }

        impl<T: ZeroCopy> CopyType for ($($t,)*)  {
            type Copy = Zero;
        }

        // SAFETY: a homogeneous tuple has the layout of a sequence of its
        // elements, without padding between them (the items below, which
        // rely on this fact, assert it at compile time), so its valid bit
        // patterns and its padding are those of its elements, whose type has
        // a fixed layout and contains no references
        unsafe impl<T: ZeroCopy> ZeroCopy for ($($t,)*)  {
            const ANY_BITS: bool = T::ANY_BITS;

            // A sequence of tuples is a sequence of elements, which depends
            // on the layout of the tuple, which is checked here, as this
            // method is called also when the tuple is the element of a
            // sequence or the field of a structure
            #[inline(always)]
            fn is_valid_bits(bytes: &[u8]) -> bool {
                const { Self::ASSERT_LAYOUT };
                T::is_valid_bits(bytes)
            }

            const NO_PADDING_BYTES: bool = {
                let () = Self::ASSERT_LAYOUT;
                T::NO_PADDING_BYTES
            };
            const __PADDING_KINDS: usize = ser::helpers::padding_kinds_of_elements::<T>();

            #[inline]
            fn clear_padding_bytes(&self, bytes: &mut [core::mem::MaybeUninit<u8>]) {
                const { Self::ASSERT_LAYOUT };
                // SAFETY: the elements of the tuple tile it, as asserted above
                let elements = unsafe {
                    core::slice::from_raw_parts(self as *const Self as *const T, Self::LEN)
                };
                ser::helpers::clear_elements(elements, bytes);
            }

            fn __clear_padding_of_kind(_kind: usize, bytes: &mut [core::mem::MaybeUninit<u8>]) {
                const { Self::ASSERT_LAYOUT };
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
            const PAD_TO: usize = T::PAD_TO;
        }

        impl<T: ZeroCopy> SerInner for ($($t,)*) {
            type SerType = Self;
            // Forwarded, not hardcoded: if the constant is false for an element
            // type with a hand-written implementation, serialization of the
            // tuple panics, too (see check_zero_copy).
            const IS_ZERO_COPY: bool = T::IS_ZERO_COPY;
            // The elements fill the tuple without padding (an assumption on
            // the layout chosen by the compiler, which is checked), so the
            // tuple has no padding if its elements have none.
            crate::__chain_constants!([T] { true } {
                let () = <Self as HomogeneousTuple>::ASSERT_LAYOUT;
            });

            #[inline(always)]
            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                const { Self::ASSERT_LAYOUT };
                ser_zero(backend, self)
            }
        }

        impl<T: ZeroCopy> HasDeserType for ($($t,)*) {
            type DeserType<'a> = &'a ($($t,)*);
            check_covariance!();
        }

        impl<T: ZeroCopy> DeserFullInner for ($($t,)*) {
            fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
                const { Self::ASSERT_LAYOUT };
                deser_full_zero::<($($t,)*)>(backend)
            }
        }

        impl<T: ZeroCopy> DeserEpsInner for ($($t,)*) {
            const EPS_ALIGN_OF: usize = crate::deser::__max_align(align_of::<Self>(), Self::PAD_TO);

            fn _deser_eps_inner<'a, const CHECKED: bool>(
                backend: &mut SliceWithPos<'a, CHECKED>,
                ) -> deser::Result<Self::DeserType<'a>> {
                const { Self::ASSERT_LAYOUT };
                deser_eps_zero(backend)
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
