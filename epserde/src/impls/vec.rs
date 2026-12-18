/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for vectors.
//!
//! `Vec<T>` is serialized as `Box<[T::SerType]>`, so a serialized vector can
//! be deserialized both as a vector and as a boxed slice.

use crate::deser;
use crate::deser::*;
use crate::ser;
use crate::ser::helpers::*;
use crate::ser::*;
use crate::traits::*;
use core::hash::Hash;

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec::Vec};

// For use with PhantomData
impl<T: TypeHash> TypeHash for Vec<T> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "Vec".hash(hasher);
        T::type_hash(hasher);
    }
}

/// Implements [`CopyType`], [`SerInner`], and the deserialization traits for an owned
/// sequence (a vector or a boxed slice) of elements of type `T`.
///
/// The second argument is the ε-copy deserialization type of the sequence when
/// `T` is deep-copy, in which `'a` is the lifetime of the serialized data.
macro_rules! impl_seq {
    ($ty:ty, $eps_deep:ty) => {
        unsafe impl<T> CopyType for $ty {
            type Copy = Deep;
        }

        impl<T: CopyType + SerInner> SerInner for $ty
        where
            $ty: SerHelper<<T as CopyType>::Copy>,
        {
            type SerType = Box<[T::SerType]>;
            const IS_ZERO_COPY: bool = false;
            unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                unsafe { SerHelper::_ser_inner(self, backend) }
            }
        }

        impl<T: ZeroCopy> SerHelper<Zero> for $ty {
            #[inline(always)]
            unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                unsafe { ser_slice_zero(backend, self) }
            }
        }

        impl<T: DeepCopy> SerHelper<Deep> for $ty {
            #[inline(always)]
            unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                unsafe { ser_slice_deep(backend, self) }
            }
        }

        // These implementations delegate to private helper traits which we
        // can specialize on in stable Rust
        impl<T: CopyType + HasDeserType> HasDeserType for $ty
        where
            $ty: DeserHelper<<T as CopyType>::Copy>,
        {
            type DeserType<'a> = <$ty as DeserHelper<<T as CopyType>::Copy>>::DeserType<'a>;
            // SAFETY: In the Zero case, DeserType<'a> = &'a [T], which is
            // covariant. In the Deep case, DeserType<'a> is a vector or a boxed
            // slice of T::DeserType<'a>; both are covariant in the type of the
            // elements, and T::DeserType is covariant (enforced by T's own
            // __check_covariance).
            crate::unsafe_assume_covariance!(T);
        }

        impl<T: CopyType> DeserFullInner for $ty
        where
            $ty: DeserFullHelper<<T as CopyType>::Copy>,
        {
            #[inline(always)]
            unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
                unsafe {
                    <$ty as DeserFullHelper<<T as CopyType>::Copy>>::_deser_full_inner_impl(backend)
                }
            }
        }

        impl<T: CopyType + HasDeserType> DeserEpsInner for $ty
        where
            $ty: DeserEpsHelper<<T as CopyType>::Copy>,
        {
            const EPS_ALIGN_OF: usize =
                <$ty as DeserEpsHelper<<T as CopyType>::Copy>>::EPS_ALIGN_OF_IMPL;

            #[inline(always)]
            unsafe fn _deser_eps_inner<'a>(
                backend: &mut SliceWithPos<'a>,
            ) -> deser::Result<Self::DeserType<'a>> {
                unsafe {
                    <$ty as DeserEpsHelper<<T as CopyType>::Copy>>::_deser_eps_inner_impl(backend)
                }
            }
        }

        impl<T: ZeroCopy> DeserHelper<Zero> for $ty {
            type DeserType<'a> = &'a [T];
        }

        impl<T: ZeroCopy> DeserFullHelper<Zero> for $ty {
            #[inline(always)]
            unsafe fn _deser_full_inner_impl(
                backend: &mut impl ReadWithPos,
            ) -> deser::Result<Self> {
                Ok(unsafe { deser_full_vec_zero(backend) }?.into())
            }
        }

        impl<T: ZeroCopy> DeserEpsHelper<Zero> for $ty {
            const EPS_ALIGN_OF_IMPL: usize = crate::deser::__max_align(align_of::<T>(), T::PAD_TO);
            #[inline(always)]
            unsafe fn _deser_eps_inner_impl<'a>(
                backend: &mut SliceWithPos<'a>,
            ) -> deser::Result<<Self as DeserHelper<Zero>>::DeserType<'a>> {
                unsafe { deser_eps_slice_zero(backend) }
            }
        }

        impl<T: DeepCopy + HasDeserType> DeserHelper<Deep> for $ty {
            type DeserType<'a> = $eps_deep;
        }

        impl<T: DeepCopy + DeserFullInner> DeserFullHelper<Deep> for $ty {
            #[inline(always)]
            unsafe fn _deser_full_inner_impl(
                backend: &mut impl ReadWithPos,
            ) -> deser::Result<Self> {
                Ok(unsafe { deser_full_vec_deep(backend) }?.into())
            }
        }

        impl<T: DeepCopy + DeserEpsInner> DeserEpsHelper<Deep> for $ty {
            const EPS_ALIGN_OF_IMPL: usize = T::EPS_ALIGN_OF;
            #[inline(always)]
            unsafe fn _deser_eps_inner_impl<'a>(
                backend: &mut SliceWithPos<'a>,
            ) -> deser::Result<<Self as DeserHelper<Deep>>::DeserType<'a>> {
                Ok(unsafe { deser_eps_vec_deep::<T>(backend) }?.into())
            }
        }
    };
}
pub(crate) use impl_seq;

impl_seq!(Vec<T>, Vec<DeserType<'a, T>>);
