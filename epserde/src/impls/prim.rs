/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for primitive types, `()`, function pointers,
//! [`PhantomData`] and [`Option`].

use crate::{check_covariance, prelude::*};
use core::hash::Hash;
use core::marker::PhantomData;
use core::mem::size_of;
use core::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize, NonZeroU8,
    NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
};
use deser::*;
use ser::*;

macro_rules! impl_prim_type_hash {
    ($($ty:ty $(=> $is_valid:expr)?),*) => {$(
        unsafe impl CopyType for $ty {
            type Copy = Zero;
            $(
                const ANY_BITS: bool = false;

                #[inline(always)]
                fn is_valid_bits(bytes: &[u8]) -> bool {
                    $is_valid(bytes)
                }
            )?
        }

        impl TypeHash for $ty {
            fn type_hash(
                hasher: &mut impl core::hash::Hasher,
            ) {
                stringify!($ty).hash(hasher);
            }
        }

        impl AlignHash for $ty {
            fn align_hash(hasher: &mut impl core::hash::Hasher, offset_of: &mut usize) {
                crate::traits::std_align_hash::<Self>(hasher, offset_of)
            }
        }

        impl PadTo for $ty {
            fn pad_to() -> usize {
                size_of::<$ty>()
            }
        }
    )*};
}

macro_rules! impl_prim_ser_des {
    ($($ty:ty),*) => {$(
        impl SerInner for $ty {
            type SerType = Self;
            // Note that primitive types are declared zero-copy to be able to
            // be part of zero-copy types, but we actually deserialize
            // them in isolation as values.
            const IS_ZERO_COPY: bool = true;

            #[inline(always)]
            unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                backend.write_all(&self.to_ne_bytes())
            }
        }

        impl DeserInner for $ty {
            type DeserType<'a> = Self;
            check_covariance!();
            #[inline(always)]
            fn eps_align_of() -> usize {
                // The value is copied, so no alignment is necessary
                1
            }

            #[inline(always)]
            unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<$ty> {
                let mut buf = [0; size_of::<$ty>()];
                backend.read_exact(&mut buf)?;
                Ok(<$ty>::from_ne_bytes(buf))
            }
            #[inline(always)]
            unsafe fn _deser_eps_inner<'a>(
                backend: &mut SliceWithPos<'a>,
            ) -> deser::Result<Self::DeserType<'a>> {
                let res = <$ty>::from_ne_bytes(
                        backend.data.get(..size_of::<$ty>()).ok_or(deser::Error::ReadError)?
                            .try_into().unwrap(),
                    );

                backend.skip(size_of::<$ty>())?;
                Ok(res)
            }
        }
    )*};
}

impl_prim_type_hash!(
    isize, i8, i16, i32, i64, i128, usize, u8, u16, u32, u64, u128, f32, f64
);
impl_prim_ser_des!(
    isize, i8, i16, i32, i64, i128, usize, u8, u16, u32, u64, u128, f32, f64
);

macro_rules! impl_nonzero_ser_des {
    ($($ty:ty => $base:ty),*) => {$(
        impl SerInner for $ty {
            type SerType = Self;
            // Note that primitive types are declared zero-copy to be able to
            // be part of zero-copy types, but we actually deserialize
            // them in isolation as values.
            const IS_ZERO_COPY: bool = true;

            #[inline(always)]
            unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                backend.write_all(&self.get().to_ne_bytes())
            }
        }

        impl DeserInner for $ty {
            type DeserType<'a> = Self;
            check_covariance!();
            #[inline(always)]
            fn eps_align_of() -> usize {
                // The value is copied, so no alignment is necessary
                1
            }

            #[inline(always)]
            unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<$ty> {
                let mut buf = [0; size_of::<$ty>()];
                backend.read_exact(&mut buf)?;
                let value = <$base>::from_ne_bytes(buf);
                if backend.is_checked() {
                    return <$ty>::new(value)
                        .ok_or(deser::Error::InvalidValue(stringify!($ty)));
                }
                // SAFETY: the value is nonzero because the data comes from a
                // correct serialization (see the Deserialize contract).
                Ok(unsafe { <$ty>::new_unchecked(value) })
            }
            #[inline(always)]
            unsafe fn _deser_eps_inner<'a>(
                backend: &mut SliceWithPos<'a>,
            ) -> deser::Result<Self::DeserType<'a>> {
                let bytes: [u8; size_of::<$ty>()] = backend
                    .data
                    .get(..size_of::<$ty>())
                    .ok_or(deser::Error::ReadError)?
                    .try_into()
                    .map_err(|_| deser::Error::ReadError)?;
                let value = <$base>::from_ne_bytes(bytes);
                let res = if backend.is_checked() {
                    <$ty>::new(value).ok_or(deser::Error::InvalidValue(stringify!($ty)))?
                } else {
                    // SAFETY: the value is nonzero because the data comes from
                    // a correct serialization (see the Deserialize contract).
                    unsafe { <$ty>::new_unchecked(value) }
                };
                backend.skip(size_of::<$ty>())?;
                Ok(res)
            }
        }
    )*};
}

/// Returns whether each group of `size_of::<T>()` bytes contains a nonzero
/// byte, that is, whether the bytes represent a sequence of nonzero integers
/// of the size of `T`.
///
/// The code has no branches, so that the compiler can vectorize it.
#[inline(always)]
fn all_nonzero<T>(bytes: &[u8]) -> bool {
    bytes
        .chunks_exact(size_of::<T>())
        .fold(true, |valid, value| {
            valid & (value.iter().fold(0, |or, &byte| or | byte) != 0)
        })
}

/// Returns whether the bytes represent a sequence of valid booleans.
///
/// The code has no branches, so that the compiler can vectorize it.
#[inline(always)]
fn all_bool(bytes: &[u8]) -> bool {
    bytes.iter().fold(0, |or, &byte| or | byte) <= 1
}

/// Returns whether the bytes represent a sequence of valid characters, that
/// is, of Unicode scalar values (at most 0x10FFFF, and not surrogates).
///
/// The code has no branches, so that the compiler can vectorize it.
#[inline(always)]
fn all_char(bytes: &[u8]) -> bool {
    bytes.chunks_exact(4).fold(true, |valid, value| {
        let value = u32::from_ne_bytes([value[0], value[1], value[2], value[3]]);
        valid & ((value < 0xD800) | (value.wrapping_sub(0xE000) <= 0x10FFFF - 0xE000))
    })
}

impl_prim_type_hash!(
    NonZeroIsize => all_nonzero::<NonZeroIsize>,
    NonZeroI8 => all_nonzero::<NonZeroI8>,
    NonZeroI16 => all_nonzero::<NonZeroI16>,
    NonZeroI32 => all_nonzero::<NonZeroI32>,
    NonZeroI64 => all_nonzero::<NonZeroI64>,
    NonZeroI128 => all_nonzero::<NonZeroI128>,
    NonZeroUsize => all_nonzero::<NonZeroUsize>,
    NonZeroU8 => all_nonzero::<NonZeroU8>,
    NonZeroU16 => all_nonzero::<NonZeroU16>,
    NonZeroU32 => all_nonzero::<NonZeroU32>,
    NonZeroU64 => all_nonzero::<NonZeroU64>,
    NonZeroU128 => all_nonzero::<NonZeroU128>
);

impl_nonzero_ser_des!(
    NonZeroIsize => isize,
    NonZeroI8 => i8,
    NonZeroI16 => i16,
    NonZeroI32 => i32,
    NonZeroI64 => i64,
    NonZeroI128 => i128,
    NonZeroUsize => usize,
    NonZeroU8 => u8,
    NonZeroU16 => u16,
    NonZeroU32 => u32,
    NonZeroU64 => u64,
    NonZeroU128 => u128
);

impl_prim_type_hash!(bool => all_bool, char => all_char, ());

// Booleans are zero-copy serialized as u8.

impl SerInner for bool {
    type SerType = Self;
    const IS_ZERO_COPY: bool = true;

    #[inline(always)]
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        let val = if *self { 1 } else { 0 };
        backend.write_all(&[val])
    }
}

impl DeserInner for bool {
    check_covariance!();
    #[inline(always)]
    fn eps_align_of() -> usize {
        // The value is copied, so no alignment is necessary
        1
    }

    #[inline(always)]
    // The transmute, unlike the coercion suggested by clippy, makes the
    // unchecked-conversion contract explicit: no validation happens here.
    #[allow(clippy::transmute_int_to_bool)]
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<bool> {
        let byte = unsafe { u8::_deser_full_inner(backend)? };
        if backend.is_checked() && !<bool as CopyType>::is_valid_bits(&[byte]) {
            return Err(deser::Error::InvalidValue("bool"));
        }
        // SAFETY: the byte is 0 or 1 because we checked it or because the
        // data comes from a correct serialization (see the Deserialize
        // contract).
        Ok(unsafe { core::mem::transmute::<u8, bool>(byte) })
    }
    type DeserType<'a> = Self;
    #[inline(always)]
    // See _deser_full_inner for the rationale of the allow.
    #[allow(clippy::transmute_int_to_bool)]
    unsafe fn _deser_eps_inner<'a>(
        backend: &mut SliceWithPos<'a>,
    ) -> deser::Result<Self::DeserType<'a>> {
        let byte = *backend.data.first().ok_or(deser::Error::ReadError)?;
        backend.skip(1)?;
        if backend.is_checked() && !<bool as CopyType>::is_valid_bits(&[byte]) {
            return Err(deser::Error::InvalidValue("bool"));
        }
        // SAFETY: the byte is 0 or 1 because we checked it or because the
        // data comes from a correct serialization (see the Deserialize
        // contract).
        Ok(unsafe { core::mem::transmute::<u8, bool>(byte) })
    }
}

// Chars are zero-copy serialized as u32.

impl SerInner for char {
    type SerType = Self;
    const IS_ZERO_COPY: bool = true;

    #[inline(always)]
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        unsafe { (*self as u32)._ser_inner(backend) }
    }
}

impl DeserInner for char {
    check_covariance!();
    #[inline(always)]
    fn eps_align_of() -> usize {
        // The value is copied, so no alignment is necessary
        1
    }

    #[inline(always)]
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        let value = unsafe { u32::_deser_full_inner(backend)? };
        if backend.is_checked() {
            return char::from_u32(value).ok_or(deser::Error::InvalidValue("char"));
        }
        // SAFETY: the value is a valid char because the data comes from a
        // correct serialization (see the Deserialize contract).
        Ok(unsafe { char::from_u32_unchecked(value) })
    }
    type DeserType<'a> = Self;
    #[inline(always)]
    unsafe fn _deser_eps_inner<'a>(
        backend: &mut SliceWithPos<'a>,
    ) -> deser::Result<Self::DeserType<'a>> {
        let value = unsafe { u32::_deser_eps_inner(backend)? };
        if backend.is_checked() {
            return char::from_u32(value).ok_or(deser::Error::InvalidValue("char"));
        }
        // SAFETY: the value is a valid char because the data comes from a
        // correct serialization (see the Deserialize contract).
        Ok(unsafe { char::from_u32_unchecked(value) })
    }
}

// () is zero-copy. No reading or writing is performed when (de)serializing it.

impl SerInner for () {
    type SerType = ();
    const IS_ZERO_COPY: bool = true;

    #[inline(always)]
    unsafe fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
        Ok(())
    }
}

impl DeserInner for () {
    check_covariance!();
    #[inline(always)]
    fn eps_align_of() -> usize {
        // Nothing is serialized, so no alignment is necessary
        1
    }

    #[inline(always)]
    unsafe fn _deser_full_inner(_backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(())
    }
    // Zero-copy zero-sized types from the standard library are ε-copy
    // deserialized by value
    type DeserType<'a> = Self;
    #[inline(always)]
    unsafe fn _deser_eps_inner<'a>(
        _backend: &mut SliceWithPos<'a>,
    ) -> deser::Result<Self::DeserType<'a>> {
        Ok(())
    }
}

// PhantomData is zero-copy. No reading or writing is performed when
// (de)serializing it. The type parameter does not have to be sized,
// but it does have to implement TypeHash, as we must be able to tell
// apart structures with different type parameters stored in a PhantomData.

unsafe impl<T: ?Sized> CopyType for PhantomData<T> {
    type Copy = Zero;
}

impl<T: ?Sized> PadTo for PhantomData<T> {
    fn pad_to() -> usize {
        0
    }
}

impl<T: ?Sized + TypeHash> TypeHash for PhantomData<T> {
    #[inline(always)]
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "PhantomData".hash(hasher);
        T::type_hash(hasher);
    }
}

impl<T: ?Sized> AlignHash for PhantomData<T> {
    #[inline(always)]
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl<T: ?Sized> SerInner for PhantomData<T> {
    type SerType = Self;
    const IS_ZERO_COPY: bool = true;

    #[inline(always)]
    unsafe fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
        Ok(())
    }
}

impl<T: ?Sized> DeserInner for PhantomData<T> {
    check_covariance!();
    #[inline(always)]
    fn eps_align_of() -> usize {
        // Nothing is serialized, so no alignment is necessary
        1
    }

    #[inline(always)]
    unsafe fn _deser_full_inner(_backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        Ok(PhantomData)
    }
    // Zero-copy zero-sized types from the standard library are ε-copy
    // deserialized by value
    type DeserType<'a> = Self;
    #[inline(always)]
    unsafe fn _deser_eps_inner<'a>(
        _backend: &mut SliceWithPos<'a>,
    ) -> deser::Result<Self::DeserType<'a>> {
        Ok(PhantomData)
    }
}

// Function pointers are not serializable, but they implement TypeHash so that
// they can be used in a PhantomData: PhantomData<fn() -> T> is the idiomatic
// marker for a type that does not own a T, as it is Send and Sync whatever T
// is. Argument and return types may be unsized.

macro_rules! impl_fn_type_hash {
    ($($a:ident),*) => {
        impl<$($a: ?Sized + TypeHash,)* R: ?Sized + TypeHash> TypeHash for fn($($a),*) -> R {
            #[inline(always)]
            fn type_hash(hasher: &mut impl core::hash::Hasher) {
                "fn(".hash(hasher);
                $(
                    <$a>::type_hash(hasher);
                )*
                ")->".hash(hasher);
                R::type_hash(hasher);
            }
        }
    };
}

macro_rules! impl_fn_type_hash_muncher {
    ($a:ident $(, $rest:ident)*) => {
        impl_fn_type_hash!($a $(, $rest)*);
        impl_fn_type_hash_muncher!($($rest),*);
    };
    () => {
        impl_fn_type_hash!();
    };
}

impl_fn_type_hash_muncher!(A0, A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11);

// Options are deep-copy types serialized as a one-byte tag (0 for None, 1 for
// Some) followed, for Some, by the value.

unsafe impl<T> CopyType for Option<T> {
    type Copy = Deep;
}

impl<T: TypeHash> TypeHash for Option<T> {
    #[inline(always)]
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        "Option".hash(hasher);
        T::type_hash(hasher);
    }
}

impl<T: AlignHash> AlignHash for Option<T> {
    fn align_hash(hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {
        T::align_hash(hasher, &mut 0);
    }
}

impl<T: SerInner> SerInner for Option<T> {
    type SerType = Option<T::SerType>;
    const IS_ZERO_COPY: bool = false;

    #[inline(always)]
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
        match self {
            None => unsafe { backend.write("Tag", &0_u8) },
            Some(val) => {
                unsafe { backend.write("Tag", &1_u8) }?;
                unsafe { backend.write("Some", val) }
            }
        }
    }
}

impl<T: DeserInner> DeserInner for Option<T> {
    // SAFETY: Option is covariant in T, and T::DeserType is covariant
    // in its lifetime (enforced by T's own __check_covariance).
    crate::unsafe_assume_covariance!(T);
    #[inline(always)]
    fn eps_align_of() -> usize {
        T::eps_align_of()
    }

    #[inline(always)]
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> deser::Result<Self> {
        let tag = unsafe { u8::_deser_full_inner(backend) }?;
        match tag {
            0 => Ok(None),
            1 => Ok(Some(unsafe { T::_deser_full_inner(backend) }?)),
            _ => Err(deser::Error::InvalidTag(tag as usize)),
        }
    }
    type DeserType<'a> = Option<DeserType<'a, T>>;
    #[inline(always)]
    unsafe fn _deser_eps_inner<'a>(
        backend: &mut SliceWithPos<'a>,
    ) -> deser::Result<Self::DeserType<'a>> {
        let tag = unsafe { u8::_deser_full_inner(backend) }?;
        match tag {
            0 => Ok(None),
            1 => Ok(Some(unsafe { T::_deser_eps_inner(backend) }?)),
            _ => Err(deser::Error::InvalidTag(tag as usize)),
        }
    }
}
