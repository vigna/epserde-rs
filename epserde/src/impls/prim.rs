/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for primitive types, nonzero integers, `()`,
//! [`PhantomData`], and [`Option`], and implementations of [`TypeHash`] only
//! for function pointers, so that they can be used in a [`PhantomData`] (e.g.,
//! `PhantomData<fn() -> T>`).
//!
//! Values of primitive types are written in native byte order; an [`Option`]
//! is written as a one-byte tag (0 for `None`, 1 for `Some`) followed, for
//! `Some`, by the value.

use crate::{check_covariance, prelude::*, traits::*};
use core::marker::PhantomData;
use core::mem::size_of;
use core::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize, NonZeroU8,
    NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
};
use deser::*;
use ser::*;

macro_rules! impl_prim_type_hash {
    (@valid_bits) => {
        crate::traits::any_bits!();
    };
    (@valid_bits $is_valid:expr) => {
        const ANY_BITS: bool = false;

        #[inline(always)]
        fn is_valid_bits(bytes: &[u8]) -> bool {
            $is_valid(bytes)
        }
    };
    ($($ty:ty $(=> $is_valid:expr)?),*) => {$(
        impl CopyType for $ty {
            type Copy = Zero;
        }

        // SAFETY: the type is primitive or a nonzero integer, so it has a fixed
        // layout without padding and contains no references; the function, if
        // any, accepts only the representations of valid values, and without a
        // function every bit pattern is a valid value
        unsafe impl ZeroCopy for $ty {
            impl_prim_type_hash!(@valid_bits $($is_valid)?);
            crate::traits::no_padding_bytes!();
        }

        impl TypeHash for $ty {
            fn type_hash(
                hasher: &mut impl core::hash::Hasher,
            ) {
                hash_str(hasher, stringify!($ty));
            }
        }

        impl AlignHash for $ty {
            fn align_hash(hasher: &mut impl core::hash::Hasher, offset_of: &mut usize) {
                crate::traits::std_align_hash::<Self>(hasher, offset_of)
            }
        }

        impl PadTo for $ty {
            // The size of () is zero, which is not a power of two
            const PAD_TO: usize = crate::deser::__max_align(size_of::<$ty>(), 1);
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
            crate::chain_constants!();

            #[inline(always)]
            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                backend.write_all(&self.to_ne_bytes())
            }
        }

        impl Deser for $ty {
            type Type<'a> = Self;
            check_covariance!();
        }

        impl DeserFullInner for $ty {
            #[inline(always)]
            fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<$ty> {
                let mut buf = [0; size_of::<$ty>()];
                backend.read_exact(&mut buf)?;
                Ok(<$ty>::from_ne_bytes(buf))
            }
        }

        impl DeserEpsInner for $ty {
            // The value is copied, so no alignment is necessary
            const EPS_ALIGN_OF: usize = 1;

            #[inline(always)]
            fn _deser_eps_inner<'a, const CHECKED: bool>(
                backend: &mut SliceWithPos<'a, CHECKED>,
            ) -> deser::Result<Self::Type<'a>> {
                // Primitive types are copied. Reading the slice directly and
                // then skipping the bytes is much slower.
                Self::_deser_full_inner(backend)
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

/// Implements [`SerInner`] and the deserialization traits for primitive types with invalid
/// bit patterns using the implementations of a base type, which is the type of
/// the serialized value.
///
/// The arguments after the base type are the conversion to the base type, the
/// test that a value of the base type is valid, which is used only in checked
/// mode, and the unchecked conversion from the base type.
macro_rules! impl_prim_ser_des_via {
    ($($ty:ty => $base:ty, $to:expr, $is_valid:expr, $new_unchecked:expr;)*) => {$(
        impl SerInner for $ty {
            type SerType = Self;
            const IS_ZERO_COPY: bool = true;
            // Validated in checked mode, in constant time
            crate::chain_constants!();

            #[inline(always)]
            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                $to(*self)._ser_inner(backend)
            }
        }

        impl Deser for $ty {
            // Note that primitive types are declared zero-copy to be able to
            // be part of zero-copy types, but we actually deserialize
            // them in isolation as values.
            type Type<'a> = Self;
            check_covariance!();
        }

        impl DeserFullInner for $ty {
            #[inline(always)]
            // The transmute used for booleans, unlike the comparison suggested
            // by clippy, makes the unchecked-conversion contract explicit: no
            // validation happens there.
            #[allow(clippy::transmute_int_to_bool)]
            fn _deser_full_inner<B: ReadWithPos>(backend: &mut B) -> deser::Result<Self> {
                let value = <$base>::_deser_full_inner(backend)?;
                if B::CHECKED && !$is_valid(value) {
                    return Err(deser::Error::InvalidValue(stringify!($ty)));
                }
                // SAFETY: in checked mode the value has just been validated;
                // in unchecked mode the promise of the unchecked backend is
                // that the value is valid for the type.
                Ok(unsafe { $new_unchecked(value) })
            }
        }

        impl DeserEpsInner for $ty {
            // The value is copied, so no alignment is necessary
            const EPS_ALIGN_OF: usize = 1;

            #[inline(always)]
            fn _deser_eps_inner<'a, const CHECKED: bool>(
                backend: &mut SliceWithPos<'a, CHECKED>,
            ) -> deser::Result<Self::Type<'a>> {
                Self::_deser_full_inner(backend)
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

impl_prim_ser_des_via!(
    NonZeroIsize => isize, NonZeroIsize::get, |value| value != 0, NonZeroIsize::new_unchecked;
    NonZeroI8 => i8, NonZeroI8::get, |value| value != 0, NonZeroI8::new_unchecked;
    NonZeroI16 => i16, NonZeroI16::get, |value| value != 0, NonZeroI16::new_unchecked;
    NonZeroI32 => i32, NonZeroI32::get, |value| value != 0, NonZeroI32::new_unchecked;
    NonZeroI64 => i64, NonZeroI64::get, |value| value != 0, NonZeroI64::new_unchecked;
    NonZeroI128 => i128, NonZeroI128::get, |value| value != 0, NonZeroI128::new_unchecked;
    NonZeroUsize => usize, NonZeroUsize::get, |value| value != 0, NonZeroUsize::new_unchecked;
    NonZeroU8 => u8, NonZeroU8::get, |value| value != 0, NonZeroU8::new_unchecked;
    NonZeroU16 => u16, NonZeroU16::get, |value| value != 0, NonZeroU16::new_unchecked;
    NonZeroU32 => u32, NonZeroU32::get, |value| value != 0, NonZeroU32::new_unchecked;
    NonZeroU64 => u64, NonZeroU64::get, |value| value != 0, NonZeroU64::new_unchecked;
    NonZeroU128 => u128, NonZeroU128::get, |value| value != 0, NonZeroU128::new_unchecked;
    bool => u8, u8::from, |value| value <= 1, core::mem::transmute::<u8, bool>;
    char => u32, u32::from, |value| char::from_u32(value).is_some(), char::from_u32_unchecked;
);

impl_prim_type_hash!(bool => all_bool, char => all_char, ());

/// Implements [`SerInner`] and the deserialization traits for a zero-sized type for which no
/// reading or writing is performed.
///
/// The arguments are the generic parameters of the implementation between
/// square brackets, the type, its only value, and the value of
/// [`SerInner::IS_ZERO_COPY`].
macro_rules! impl_unit_ser_des {
    ([$($g:tt)*] $ty:ty, $value:expr, $is_zero_copy:literal) => {
        impl<$($g)*> SerInner for $ty {
            type SerType = Self;
            const IS_ZERO_COPY: bool = $is_zero_copy;
            crate::chain_constants!();

            #[inline(always)]
            fn _ser_inner(&self, _backend: &mut impl WriteWithNames) -> ser::Result<()> {
                Ok(())
            }
        }

        impl<$($g)*> Deser for $ty {
            // Zero-sized types from the standard library are ε-copy deserialized
            // by value
            type Type<'a> = Self;
            crate::check_covariance!();
        }

        impl<$($g)*> DeserFullInner for $ty {
            #[inline(always)]
            fn _deser_full_inner<B: ReadWithPos>(_backend: &mut B) -> deser::Result<Self> {
                Ok($value)
            }
        }

        impl<$($g)*> DeserEpsInner for $ty {
            // Nothing is serialized, so no alignment is necessary
            const EPS_ALIGN_OF: usize = 1;

            #[inline(always)]
            fn _deser_eps_inner<'a, const CHECKED: bool>(
                _backend: &mut SliceWithPos<'a, CHECKED>,
            ) -> deser::Result<Self::Type<'a>> {
                Ok($value)
            }
        }
    };
}
pub(crate) use impl_unit_ser_des;

// () is zero-copy. No reading or writing is performed when (de)serializing it.

impl_unit_ser_des!([](), (), true);

// PhantomData is zero-copy. No reading or writing is performed when
// (de)serializing it. The type parameter does not have to be sized,
// but it does have to implement TypeHash, as we must be able to tell
// apart structures with different type parameters stored in a PhantomData.

impl<T: ?Sized> CopyType for PhantomData<T> {
    type Copy = Zero;
}

// SAFETY: the type is zero-sized
unsafe impl<T: ?Sized + TypeHash + 'static> ZeroCopy for PhantomData<T> {
    crate::traits::any_bits!();
    crate::traits::no_padding_bytes!();
}

impl<T: ?Sized> PadTo for PhantomData<T> {
    const PAD_TO: usize = 1;
}

impl<T: ?Sized + TypeHash> TypeHash for PhantomData<T> {
    #[inline(always)]
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        hash_str(hasher, "PhantomData");
        T::type_hash(hasher);
    }
}

impl<T: ?Sized> AlignHash for PhantomData<T> {
    #[inline(always)]
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {}
}

impl_unit_ser_des!([T: ?Sized] PhantomData<T>, PhantomData, true);

// Function pointers are not serializable, but they implement TypeHash so that
// they can be used in a PhantomData: PhantomData<fn() -> T> is the idiomatic
// marker for a type that does not own a T, as it is Send and Sync whatever T
// is. Argument and return types may be unsized.

macro_rules! impl_fn_type_hash {
    ($($a:ident),*) => {
        impl<$($a: ?Sized + TypeHash,)* R: ?Sized + TypeHash> TypeHash for fn($($a),*) -> R {
            #[inline(always)]
            fn type_hash(hasher: &mut impl core::hash::Hasher) {
                hash_str(hasher, "fn(");
                $(
                    <$a>::type_hash(hasher);
                )*
                hash_str(hasher, ")->");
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

/// Implements the traits of ε-serde for an enum of the standard library, which
/// is deep-copy and serialized as a one-byte tag followed by the content of the
/// variant, if any.
///
/// The arguments are the type, the string hashed by its type hash, and, for
/// each variant, the tag and the type of the content.
macro_rules! impl_enum {
    ($ty:ident<$($p:ident),+>, $name:expr, {
        $($tag:literal => $variant:ident $(($val:ident: $q:ident))?),+ $(,)?
    }) => {
        impl<$($p),+> CopyType for $ty<$($p),+> {
            type Copy = Deep;
        }

        impl<$($p: TypeHash),+> TypeHash for $ty<$($p),+> {
            fn type_hash(hasher: &mut impl core::hash::Hasher) {
                hash_str(hasher, $name);
                $($p::type_hash(hasher);)+
            }
        }

        impl<$($p: AlignHash),+> AlignHash for $ty<$($p),+> {
            fn align_hash(hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {
                $($p::align_hash(hasher, &mut 0);)+
            }
        }

        impl<$($p: SerInner),+> SerInner for $ty<$($p),+> {
            type SerType = $ty<$($p::SerType),+>;
            // Tags are validated in both modes
            crate::chain_constants!($($p),+);

            #[inline(always)]
            fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> ser::Result<()> {
                match self {$(
                    $ty::$variant $(($val))? => {
                        backend.write("Tag", &$tag)?;
                        $(backend.write(stringify!($variant), $val)?;)?
                    }
                )+}
                Ok(())
            }
        }

        impl<$($p: Deser),+> Deser for $ty<$($p),+> {
            type Type<'a> = $ty<$(DeserType<'a, $p>),+>;
            // SAFETY: the enum is covariant in its parameters, and their
            // DeserType is covariant (enforced by their own
            // __check_covariance).
            crate::unsafe_assume_covariance!($($p),+);
        }

        impl<$($p: DeserFullInner),+> DeserFullInner for $ty<$($p),+> {
            #[inline(always)]
            // The parameter is not named B, as ControlFlow has a parameter B
            fn _deser_full_inner<R: ReadWithPos>(backend: &mut R) -> deser::Result<Self> {
                match u8::_deser_full_inner(backend)? {
                    $($tag => Ok($ty::$variant $(($q::_deser_full_inner(backend)?))?),)+
                    tag => Err(deser::Error::InvalidTag(tag as usize)),
                }
            }
        }

        impl<$($p: DeserEpsInner),+> DeserEpsInner for $ty<$($p),+> {
            const EPS_ALIGN_OF: usize = {
                let mut align = 1;
                $(align = crate::deser::__max_align(align, $p::EPS_ALIGN_OF);)+
                align
            };

            #[inline(always)]
            fn _deser_eps_inner<'a, const CHECKED: bool>(
                backend: &mut SliceWithPos<'a, CHECKED>,
            ) -> deser::Result<Self::Type<'a>> {
                match u8::_deser_full_inner(backend)? {
                    $($tag => Ok($ty::$variant $(($q::_deser_eps_inner(backend)?))?),)+
                    tag => Err(deser::Error::InvalidTag(tag as usize)),
                }
            }
        }
    };
}
pub(crate) use impl_enum;

// Options are serialized as a one-byte tag (0 for None, 1 for Some) followed,
// for Some, by the value.

impl_enum!(Option<T>, "Option", { 0_u8 => None, 1_u8 => Some(val: T) });
