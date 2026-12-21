/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for arrays.
//!
//! Arrays of zero-copy types are zero-copy: they are written as a block of
//! memory, and ε-copy deserialized as a reference to an array (`&[T; N]`).
//! Arrays of deep-copy types are written element by element, and their
//! deserialization type is an array of the deserialization types of the
//! elements.

use crate::prelude::*;
use crate::traits::*;
use core::mem::MaybeUninit;
use deser::{helpers::*, *};
use ser::{helpers::*, *};

impl<T: CopyType, const N: usize> CopyType for [T; N] {
    type Copy = T::Copy;
}

// SAFETY: an array has the layout of a sequence of its elements, without
// padding between them, so its valid bit patterns and its padding are those of
// its elements, whose type has a fixed layout and contains no references
unsafe impl<T: ZeroCopy, const N: usize> ZeroCopy for [T; N] {
    // An array of length zero has a single value
    const ANY_BITS: bool = N == 0 || T::ANY_BITS;

    // A sequence of arrays is a sequence of elements
    #[inline(always)]
    fn is_valid_bits(bytes: &[u8]) -> bool {
        T::is_valid_bits(bytes)
    }

    const NO_PADDING_BYTES: bool = N == 0 || T::NO_PADDING_BYTES;
    const __PADDING_KINDS: usize = ser::helpers::padding_kinds_of_elements::<T>();

    #[inline]
    fn clear_padding_bytes(&self, bytes: &mut [MaybeUninit<u8>]) {
        ser::helpers::clear_elements(self, bytes);
    }

    fn __clear_padding_of_kind(_kind: usize, bytes: &mut [MaybeUninit<u8>]) {
        ser::helpers::clear_elements_of_single_kind::<T>(bytes);
    }
}

impl<T: TypeHash, const N: usize> TypeHash for [T; N] {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        hash_str(hasher, "[]");
        hash_usize(hasher, N);
        T::type_hash(hasher);
    }
}

impl<T: AlignHash, const N: usize> AlignHash for [T; N] {
    fn align_hash(hasher: &mut impl core::hash::Hasher, offset_of: &mut usize) {
        if N == 0 {
            return;
        }
        T::align_hash(hasher, offset_of);
        *offset_of += (N - 1) * size_of::<T>();
    }
}

impl<T: PadTo, const N: usize> PadTo for [T; N] {
    const PAD_TO: usize = T::PAD_TO;
}

impl<T: CopyType + SerInner, const N: usize> SerInner for [T; N]
where
    [T; N]: SerHelper<<T as CopyType>::Copy>,
{
    type SerType = [T::SerType; N];
    const IS_ZERO_COPY: bool = T::IS_ZERO_COPY;
    helper_constants!([T; N], <T as CopyType>::Copy);
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        SerHelper::_ser_inner(self, backend)
    }
}

/// Defines the constants of [`SerHelper`] for an array of `N` elements of type
/// `T`: arrays have no padding between elements, and their elements are
/// validated in time bounded by the size of the array, so the constants are
/// those of the elements; arrays of length zero have no elements.
macro_rules! array_constants {
    () => {
        const NO_PADDING: bool = N == 0 || <T as SerInner>::NO_PADDING;
        const NO_BIT_SCAN: bool = N == 0 || <T as SerInner>::NO_BIT_SCAN;
        const NO_UTF8_SCAN: bool = N == 0 || <T as SerInner>::NO_UTF8_SCAN;
        const ASSERTIONS: () = crate::checked::__chain_assertions::<T>();
    };
}

impl<T: ZeroCopy, const N: usize> SerHelper<Zero> for [T; N] {
    array_constants!();

    #[inline(always)]
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        ser_zero(backend, self)
    }
}

impl<T: DeepCopy, const N: usize> SerHelper<Deep> for [T; N] {
    array_constants!();

    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        for item in self.iter() {
            backend.write("item", item)?;
        }
        Ok(())
    }
}

impl<T: CopyType + Deser, const N: usize> Deser for [T; N]
where
    [T; N]: DeserHelper<<T as CopyType>::Copy>,
{
    type Type<'a> = <[T; N] as DeserHelper<<T as CopyType>::Copy>>::DeserType<'a>;
    // SAFETY: In the Zero case, Deser::Type<'a> = &'a [T; N], which is
    // covariant. In the Deep case, Deser::Type<'a> = [DeserType<'a, T>; N];
    // arrays are covariant in their element type, and T::Type is covariant
    // (enforced by T's own __check_covariance).
    crate::unsafe_assume_covariance!(T);
}

impl<T: CopyType, const N: usize> DeserFullInner for [T; N]
where
    [T; N]: DeserFullHelper<<T as CopyType>::Copy>,
{
    #[inline(always)]
    fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
        <[T; N] as DeserFullHelper<<T as CopyType>::Copy>>::_deser_full_inner_impl(backend)
    }
}

impl<T: CopyType + Deser, const N: usize> DeserEpsInner for [T; N]
where
    [T; N]: DeserEpsHelper<<T as CopyType>::Copy>,
{
    const EPS_ALIGN_OF: usize = <[T; N] as DeserEpsHelper<<T as CopyType>::Copy>>::EPS_ALIGN_OF;

    #[inline(always)]
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::Type<'a>> {
        <[T; N] as DeserEpsHelper<<T as CopyType>::Copy>>::_deser_eps_inner_impl(backend)
    }
}

impl<T: ZeroCopy, const N: usize> DeserHelper<Zero> for [T; N] {
    type DeserType<'a> = &'a [T; N];
}

impl<T: ZeroCopy, const N: usize> DeserFullHelper<Zero> for [T; N] {
    #[inline(always)]
    fn _deser_full_inner_impl<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
        deser_full_zero(backend)
    }
}

impl<T: ZeroCopy, const N: usize> DeserEpsHelper<Zero> for [T; N] {
    const EPS_ALIGN_OF: usize = crate::deser::__max_align(align_of::<T>(), T::PAD_TO);

    #[inline(always)]
    fn _deser_eps_inner_impl<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<<Self as DeserHelper<Zero>>::DeserType<'a>> {
        deser_eps_zero(backend)
    }
}

/// Initializes an array element by element, dropping the already-initialized
/// prefix if the initialization of an element fails or panics, and returning
/// the error if it fails.
fn try_init_array<T, const N: usize>(
    mut init: impl FnMut() -> deser::Result<T>,
) -> deser::Result<[T; N]> {
    /// Drops the initialized prefix on unwind or early return.
    struct Guard<T> {
        first: *mut T,
        init: usize,
    }
    impl<T> Drop for Guard<T> {
        fn drop(&mut self) {
            for j in 0..self.init {
                // SAFETY: the first self.init slots have been initialized
                unsafe { self.first.add(j).drop_in_place() };
            }
        }
    }

    let mut res = MaybeUninit::<[T; N]>::uninit();
    let mut guard = Guard {
        first: res.as_mut_ptr() as *mut T,
        init: 0,
    };
    for i in 0..N {
        // SAFETY: the i-th slot of the array is in bounds
        unsafe { guard.first.add(i).write(init()?) };
        guard.init = i + 1;
    }
    core::mem::forget(guard);
    // SAFETY: all N slots of the array have been initialized
    Ok(unsafe { res.assume_init() })
}

impl<T: DeepCopy + Deser, const N: usize> DeserHelper<Deep> for [T; N] {
    type DeserType<'a> = [DeserType<'a, T>; N];
}

impl<T: DeepCopy + DeserFullInner, const N: usize> DeserFullHelper<Deep> for [T; N] {
    fn _deser_full_inner_impl<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
        try_init_array(|| T::_deser_full_inner(backend))
    }
}

impl<T: DeepCopy + DeserEpsInner, const N: usize> DeserEpsHelper<Deep> for [T; N] {
    const EPS_ALIGN_OF: usize = T::EPS_ALIGN_OF;

    fn _deser_eps_inner_impl<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<<Self as DeserHelper<Deep>>::DeserType<'a>> {
        try_init_array(|| T::_deser_eps_inner(backend))
    }
}
