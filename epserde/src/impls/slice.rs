/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for references to slices.
//!
//! References to slices are serialized as boxed slices, so the data they write
//! is the same written by a vector or by a boxed slice with the same elements;
//! see the [example] in the crate documentation.
//!
//! A reference to a slice of zero-copy values supports ε-copy deserialization,
//! and its deserialization type is a reference to a slice of the serialized
//! data. As a reference cannot own the elements, references to slices do not
//! support full-copy deserialization: use a vector or a boxed slice.
//!
//! We provide a type hash for `[T]` so that it can be used in [`PhantomData`].
//!
//! [example]: crate#example-structures-containing-references-to-slices
//! [`PhantomData`]: core::marker::PhantomData

use core::hash::Hash;

use crate::{check_covariance, prelude::*};
use deser::*;
use ser::*;

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec::Vec};

// For use with PhantomData
impl<T: TypeHash> TypeHash for [T] {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "[]".hash(hasher);
        T::type_hash(hasher);
    }
}

// For use with PhantomData
impl<T: TypeHash> TypeHash for &[T] {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "&[]".hash(hasher);
        T::type_hash(hasher);
    }
}

// For use with PhantomData
impl<T: TypeHash> TypeHash for &mut [T] {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "&mut[]".hash(hasher);
        T::type_hash(hasher);
    }
}

impl<T: ZeroCopy> SerHelper<Zero> for [T] {
    zero_seq_constants!(T);

    #[inline(always)]
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        ser_slice_zero(backend, self)
    }
}

impl<T: DeepCopy> SerHelper<Deep> for [T] {
    crate::chain_constants!(T);

    #[inline(always)]
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        ser_slice_deep(backend, self)
    }
}

/// Implements [`CopyType`] and [`SerInner`] for references to slices, which are
/// serialized as the slice.
macro_rules! impl_slice_ref {
    ($($ty:ty),*) => {$(
        impl<T> CopyType for $ty {
            type Copy = Deep;
        }

        impl<T: CopyType + SerInner> SerInner for $ty
        where
            [T]: SerHelper<<T as CopyType>::Copy>,
        {
            type SerType = Box<[T::SerType]>;
            const IS_ZERO_COPY: bool = false;
            helper_constants!([T], <T as CopyType>::Copy);

            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                SerHelper::_ser_inner(&**self, backend)
            }
        }
    )*};
}

impl_slice_ref!(&[T], &mut [T]);

impl<T: ZeroCopy> HasDeserType for &[T] {
    type DeserType<'a> = &'a [T];
    check_covariance!();
}

impl<T: ZeroCopy> DeserEpsInner for &[T] {
    // The data is that of a vector
    const EPS_ALIGN_OF: usize = <Vec<T> as DeserEpsHelper<Zero>>::EPS_ALIGN_OF_IMPL;

    #[inline(always)]
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::DeserType<'a>> {
        deser_eps_slice_zero(backend)
    }
}
