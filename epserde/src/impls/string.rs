/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for strings.
//!
//! The string types `String`, `Box<str>`, and `&str` have the same
//! serialization type, `Box<str>`, and the same deserialization type, `&str`.
//! Thus, you can serialize a `String` and fully deserialize it as `Box<str>`.
//!
//! Similarly to the case of [slices], `&str` supports ε-copy deserialization
//! only, as a reference cannot own the string.
//!
//! We implement [`TypeHash`] for `str` so that it can be used in
//! [`PhantomData`].
//!
//! [slices]: crate::impls::slice
//! [`PhantomData`]: core::marker::PhantomData

use crate::{check_covariance, prelude::*};
use core::hash::Hash;
use deser::*;
use ser::*;

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;

impl CopyType for String {
    type Copy = Deep;
}

#[cfg(not(feature = "std"))]
use alloc::string::String;

impl TypeHash for String {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "String".hash(hasher);
    }
}

/// Implements [`SerInner`] for string types, which are serialized as a boxed
/// string slice.
macro_rules! impl_ser_string {
    ($($ty:ty),*) => {$(
        impl SerInner for $ty {
            type SerType = Box<str>;
            // The bytes of a string are written as a zero-copy slice, but
            // strings themselves are not zero-copy.
            const IS_ZERO_COPY: bool = false;
            // Checked to be valid UTF-8 in checked mode, in linear time
            crate::chain_constants!(; no_utf8_scan = false);

            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                ser_slice_zero(backend, self.as_bytes())
            }
        }
    )*};
}

impl_ser_string!(String, Box<str>, &str);

impl HasDeserType for String {
    type DeserType<'a> = &'a str;
    check_covariance!();
}

impl DeserFullInner for String {
    fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        let slice = deser_full_vec_zero(backend)?;
        if backend.is_checked() {
            return String::from_utf8(slice).map_err(|e| deser::Error::InvalidUtf8(e.utf8_error()));
        }
        // SAFETY: the backend is in unchecked mode, as in checked mode we
        // returned above after validating the bytes; the promise of the
        // unchecked backend is that the bytes are valid UTF-8.
        Ok(unsafe { String::from_utf8_unchecked(slice) })
    }
}

impl DeserEpsInner for String {
    // Strings are serialized as sequences of bytes
    const EPS_ALIGN_OF: usize = align_of::<u8>();

    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::DeserType<'a>> {
        let slice = deser_eps_slice_zero(backend)?;
        if backend.is_checked() {
            return core::str::from_utf8(slice).map_err(deser::Error::InvalidUtf8);
        }
        // SAFETY: the backend is in unchecked mode, as in checked mode we
        // returned above after validating the bytes; the promise of the
        // unchecked backend is that the bytes are valid UTF-8.
        Ok({
            unsafe {
                #[allow(clippy::transmute_bytes_to_str)]
                core::mem::transmute::<&'_ [u8], &'_ str>(slice)
            }
        })
    }
}

impl CopyType for Box<str> {
    type Copy = Deep;
}

impl TypeHash for Box<str> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "Box<str>".hash(hasher);
    }
}

impl AlignHash for Box<str> {
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl HasDeserType for Box<str> {
    type DeserType<'a> = &'a str;
    check_covariance!();
}

impl DeserFullInner for Box<str> {
    #[inline(always)]
    fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(String::_deser_full_inner(backend)?.into_boxed_str())
    }
}

impl DeserEpsInner for Box<str> {
    // Strings are serialized as sequences of bytes
    const EPS_ALIGN_OF: usize = align_of::<u8>();

    #[inline(always)]
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::DeserType<'a>> {
        String::_deser_eps_inner(backend)
    }
}

// For use with PhantomData
impl TypeHash for str {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "str".hash(hasher);
    }
}

impl TypeHash for &str {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "&str".hash(hasher);
    }
}
impl CopyType for &str {
    type Copy = Deep;
}

impl HasDeserType for &str {
    type DeserType<'a> = &'a str;
    check_covariance!();
}

impl DeserEpsInner for &str {
    // Strings are serialized as sequences of bytes
    const EPS_ALIGN_OF: usize = align_of::<u8>();

    #[inline(always)]
    fn _deser_eps_inner<'a, const CHECKED: bool>(
        backend: &mut SliceWithPos<'a, CHECKED>,
    ) -> deser::Result<Self::DeserType<'a>> {
        String::_deser_eps_inner(backend)
    }
}
