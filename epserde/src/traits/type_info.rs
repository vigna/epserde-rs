/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Traits computing information about a type.

use crate::pad_align_to;
use core::hash::Hasher;
use sha2::{Digest, Sha256};

use super::ZeroCopy;

/// A [`core::hash::Hasher`] that accumulates the bytes fed to it into a
/// [SHA-256] digest.
///
/// This is the hasher used to compute the type and alignment [hashes stored in
/// the header]. [`TypeHash`] and [`AlignHash`] only ever feed data into a
/// [`core::hash::Hasher`]; they never call [`finish`]. This wrapper exploits
/// that: [`write`] forwards the bytes to the SHA-256 state, while [`finish`] is
/// unreachable, since its 64-bit return value cannot represent the 256-bit
/// digest. Call [`CryptoHasher::finalize`] to obtain the digest instead.
///
/// [`finish`]: core::hash::Hasher::finish
/// [`write`]: core::hash::Hasher::write
/// [hashes stored in the header]: crate#serialization-and-deserialization
/// [SHA-256]: https://docs.rs/sha2/0.10/sha2/type.Sha256.html
#[derive(Clone)]
pub struct CryptoHasher(Sha256);

impl CryptoHasher {
    /// Creates a new hasher with a fresh SHA-256 state.
    pub fn new() -> Self {
        Self(Sha256::new())
    }

    /// Consumes the hasher and returns the 256-bit digest of the bytes fed to
    /// it.
    pub fn finalize(self) -> [u8; 32] {
        let mut digest = [0u8; 32];
        digest.copy_from_slice(self.0.finalize().as_slice());
        digest
    }
}

/// Returns the type hash and the alignment hash of a type, as stored in the
/// header.
pub(crate) fn header_hashes<S: TypeHash + AlignHash>() -> ([u8; 32], [u8; 32]) {
    let mut type_hasher = CryptoHasher::new();
    S::type_hash(&mut type_hasher);
    let mut align_hasher = CryptoHasher::new();
    S::align_hash(&mut align_hasher, &mut 0);
    (type_hasher.finalize(), align_hasher.finalize())
}

/// Feeds a string to a hasher, as the type and alignment hashes do.
///
/// The bytes of the string are followed by the byte 0xFF, which does not occur
/// in UTF-8, so that consecutive strings are delimited. The bytes are passed
/// to [`Hasher::write`] only: see [`TypeHash`] for the reason.
#[inline(always)]
pub fn hash_str(hasher: &mut impl Hasher, s: &str) {
    hasher.write(s.as_bytes());
    hasher.write(&[0xFF]);
}

/// Feeds a `usize` to a hasher, as the type and alignment hashes do.
///
/// The bytes of the value, in native endianness, are passed to
/// [`Hasher::write`] only: see [`TypeHash`] for the reason.
#[inline(always)]
pub fn hash_usize(hasher: &mut impl Hasher, n: usize) {
    hasher.write(&n.to_ne_bytes());
}

/// Feeds the value of a const parameter to a hasher. Used by the code generated
/// by the Epserde derive macro.
///
/// The value is fed as its bytes in native endianness; a `bool` is a byte, and
/// a `char` is a `u32`.
#[doc(hidden)]
pub trait ConstParamHash {
    fn const_param_hash(&self, hasher: &mut impl Hasher);
}

macro_rules! impl_const_param_hash {
    ($($ty:ty),*) => {$(
        impl ConstParamHash for $ty {
            #[inline(always)]
            fn const_param_hash(&self, hasher: &mut impl Hasher) {
                hasher.write(&self.to_ne_bytes());
            }
        }
    )*};
}

impl_const_param_hash!(
    u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize
);

impl ConstParamHash for bool {
    #[inline(always)]
    fn const_param_hash(&self, hasher: &mut impl Hasher) {
        hasher.write(&[*self as u8]);
    }
}

impl ConstParamHash for char {
    #[inline(always)]
    fn const_param_hash(&self, hasher: &mut impl Hasher) {
        hasher.write(&(*self as u32).to_ne_bytes());
    }
}

impl Default for CryptoHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl core::hash::Hasher for CryptoHasher {
    fn write(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn finish(&self) -> u64 {
        unreachable!("`CryptoHasher` produces a 256-bit digest; use `CryptoHasher::finalize`")
    }
}

/// Recursively computes a type hash for a type.
///
/// [`type_hash`] is a recursive function that computes information about a
/// type. It is used to check that the serialization type of the data being
/// deserialized matches the serialization type of the data that was written.
///
/// The type hasher should store information about the name and the type of the
/// fields of a type, and the name of the type itself.
///
/// The hashes are stored in serialized data, so the bytes fed to the hasher
/// must never change. Implementations must pass data to the hasher using
/// [`hash_str`], [`hash_usize`], or [`Hasher::write`] directly, and never using
/// [`Hash`]: the bytes that the implementations of [`Hash`] of the standard
/// library pass to a hasher might change with the version of the compiler.
///
/// When serializing an instance of type `T`, [`SerType<T>`] must implement this
/// trait.
///
/// Additionally, it is recommended that commonly used types implement this
/// trait, even if their serialization type is different, so that they can be
/// arguments of [`PhantomData`]. The type hash of [`PhantomData`] is computed
/// from the type hash of its argument, and not from that of the serialization
/// type of its argument: thus, the type hash of `PhantomData<Vec<usize>>` is
/// different from that of `PhantomData<Box<[usize]>>`, even if `Vec<usize>`
/// and `Box<[usize]>` have the same serialization type.
///
/// [`type_hash`]: TypeHash::type_hash
/// [`SerType<T>`]: crate::ser::SerInner::SerType
/// [`PhantomData`]: core::marker::PhantomData
/// [`Hash`]: core::hash::Hash
pub trait TypeHash {
    /// Accumulates type information in `hasher`.
    fn type_hash(hasher: &mut impl core::hash::Hasher);
}

/// Recursively computes an alignment hash for a type.
///
/// [`align_hash`] is a recursive function that computes alignment information
/// about the zero-copy data of a type. It is used to check that the alignment
/// (and thus padding) of data that is zero-copied matches the alignment at
/// serialization time.
///
/// More precisely, `offset_of` is the offset at which the type is assumed to be
/// stored. A primitive type hashes in the padding necessary to make `offset_of`
/// a multiple of its alignment, and its size, and increases `offset_of` by
/// both. A zero-copy type deriving `Epserde` hashes in its size and its `repr`
/// attributes, and then its fields, starting from `offset_of`; finally, it
/// increases `offset_of` by its size.
///
/// Deep-copy containers whose serialized form embeds zero-copy data (e.g.,
/// boxed slices, options, results) must forward [`align_hash`] to each such
/// component with a fresh `offset_of` equal to zero, since the component is
/// realigned in the stream. A no-op implementation is acceptable only when
/// the embedded zero-copy data is byte-like, that is, when its layout cannot
/// differ across architectures: for example, `Box<str>` implements
/// [`AlignHash`] as a no-op because its serialized form contains only bytes.
///
/// Data must be passed to the hasher as described in the documentation of
/// [`TypeHash`].
///
/// When serializing an instance of type `T`, [`SerType<T>`] must implement this
/// trait. Thus, if `T` is different from its serialization type it is not
/// necessary to implement this trait for `T`. For example, [`String`] does not
/// need to implement this trait, because its serialization type is `Box<str>`,
/// which indeed implements this trait.
///
/// [`align_hash`]: AlignHash::align_hash
/// [`SerType<T>`]: crate::ser::SerInner::SerType
/// [`String`]: https://doc.rust-lang.org/alloc/string/struct.String.html
pub trait AlignHash {
    /// Accumulates alignment information in `hasher`, assuming that the
    /// current position is `offset_of`.
    fn align_hash(hasher: &mut impl core::hash::Hasher, offset_of: &mut usize);
}

/// A function providing a reasonable default
/// implementation of [`AlignHash::align_hash`] for basic sized types.
pub(crate) fn std_align_hash<T: ZeroCopy>(
    hasher: &mut impl core::hash::Hasher,
    offset_of: &mut usize,
) {
    let padding = pad_align_to(*offset_of, core::mem::align_of::<T>());
    hash_usize(hasher, padding);
    hash_usize(hasher, core::mem::size_of::<T>());
    *offset_of += padding;
    *offset_of += core::mem::size_of::<T>();
}

/// A trait providing the _padding boundary_ of zero-copy types: the serialized
/// data of a zero-copy type starts at a position that is a multiple of its
/// padding boundary.
///
/// We use the constant [`PadTo::PAD_TO`] to generate padding
/// before storing a zero-copy type. Note that this is different from the
/// padding used to align the same type inside a struct, which is not under our
/// control and is given by [`core::mem::align_of`].
///
/// The value of the constant is computed by maximizing the
/// alignment required by the type itself (i.e., [`core::mem::align_of`]) and
/// the [`PadTo::PAD_TO`] of its fields; moreover, [`PadTo::PAD_TO`] of
/// primitive types is defined using the size, rather than the value returned by
/// [`core::mem::align_of`]. In this way we increase interoperability between
/// architectures with different alignment requirements for the same types
/// (e.g., 4 or 8 bytes for `u64`).
///
/// By maximizing with [`core::mem::align_of`] we ensure that we provide
/// sufficient alignment in case the attribute `repr(align(N))` was specified.
///
/// To know the alignment necessary to ε-copy deserialize a type, use the
/// constant [`DeserEpsInner::EPS_ALIGN_OF`].
///
/// Deep-copy types do not need to implement [`PadTo`].
///
/// [`DeserEpsInner::EPS_ALIGN_OF`]: crate::deser::DeserEpsInner::EPS_ALIGN_OF
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not zero-copy, as it does not implement `PadTo`, so it cannot be the type of a field of a zero-copy type",
    label = "`{Self}` does not implement `PadTo`",
    note = "types deriving `Epserde` are zero-copy only if they are declared as such with `#[epserde(zero_copy)]`; `Option`, `Vec`, and `String` are always deep-copy",
    note = "if `{Self}` is deep-copy, a type with a field of type `{Self}` must be deep-copy, too",
    note = "if `{Self}` is a type parameter, restrict it with `ZeroCopy`"
)]
pub trait PadTo: Sized {
    /// The padding boundary (in bytes) of this type: its serialized data
    /// starts at a position that is a multiple of this value.
    ///
    /// The value must be a power of two; the value one (used by zero-sized
    /// types such as [`PhantomData`]) imposes no alignment.
    ///
    /// [`PhantomData`]: core::marker::PhantomData
    const PAD_TO: usize;
}
