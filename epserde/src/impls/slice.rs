/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Convenience implementation for references to slices.
//!
//! In theory all types serialized by ε-serde must not contain references.
//! However, we provide a convenience implementation that serializes references
//! to slices as boxed slices.
//!
//! Note, however, that you must deserialize the slice as a vector or as a
//! boxed slice, even when it appears as a type parameter; see the [example] in
//! the crate documentation.
//!
//! We provide a type hash for `[T]` so that it can be used in [`PhantomData`].
//!
//! [example]: crate#example-structures-containing-references-to-slices
//! [`PhantomData`]: core::marker::PhantomData

use core::hash::Hash;

use crate::prelude::*;
use ser::*;

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;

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
        unsafe impl<T> CopyType for $ty {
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
