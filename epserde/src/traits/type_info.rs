/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Traits computing information about a type.

use crate::pad_align_to;
use core::hash::Hash;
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
/// [hashes stored in the header]: crate::ser::write_header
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
        unreachable!("CryptoHasher produces a 256-bit digest; use CryptoHasher::finalize")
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
/// When serializing an instance of type `T`, [`SerType<T>`] must implement this
/// trait.
///
/// Additionally, it is recommended that commonly used types implement this
/// trait, even if their serialization type is different, because it makes it
/// possible to use correctly [`PhantomData`], which implements its type hash
/// using its argument type hash, and not the type hash of the serialization
/// type of its argument, so the type hash of `PhantomData<Vec<usize>>` is
/// different from that of `PhantomData<Box<[usize]>>` even if the type hash of
/// the serialization type of `Vec<usize>` and `Box<[usize]>` is the same.
///
/// [`type_hash`]: TypeHash::type_hash
/// [`SerType<T>`]: crate::ser::SerInner::SerType
/// [`PhantomData`]: core::marker::PhantomData
pub trait TypeHash {
    /// Accumulates type information in `hasher`.
    fn type_hash(hasher: &mut impl core::hash::Hasher);

    /// Calls [`TypeHash::type_hash`] on a value.
    fn type_hash_val(&self, hasher: &mut impl core::hash::Hasher) {
        Self::type_hash(hasher);
    }
}

/// Recursively computes an alignment hash for a zero-copy type.
///
/// [`align_hash`] is a recursive function that computes alignment information
/// about zero-copy types. It is used to check that the alignment (and thus
/// padding) of data that is zero-copied matches the alignment at serialization
/// time.
///
/// More precisely, at each call a zero-copy type looks at `offset_of`, assuming
/// that the type is stored at that offset in the structure, hashes in the
/// padding necessary to make `offset_of` a multiple of [`core::mem::align_of`]
/// the type, hashes in the type size, and finally increases `offset_of` by
/// [`core::mem::size_of`] the type.
///
/// Deep-copy containers whose serialized form embeds zero-copy data (e.g.,
/// boxed slices, options, results) must forward [`align_hash`] to each such
/// component with a fresh `offset_of` equal to zero, since the component is
/// realigned in the stream. A no-op implementation is acceptable only when
/// the embedded zero-copy data is byte-like, that is, when its layout cannot
/// differ across architectures: for example, `Box<str>` implements
/// [`AlignHash`] as a no-op because its serialized form contains only bytes.
///
/// When serializing an instance of type `T`, [`SerType<T>`] must implement this
/// trait. Thus, if `T` different from its serialization type it is not
/// necessary to implement this trait for `T`. For example, [`String`] does not
/// need to implement this trait, because its serialization type is `Box<str>`,
/// which indeed implements this trait.
///
/// [`align_hash`]: AlignHash::align_hash
/// [`SerType<T>`]: crate::ser::SerInner::SerType
/// [`String`]: https://doc.rust-lang.org/alloc/string/struct.String.html
pub trait AlignHash {
    /// Accumulates alignment information in `hasher` assuming to be positioned
    /// at `offset_of`.
    fn align_hash(_hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize);

    /// Calls [`AlignHash::align_hash`] on a value.
    fn align_hash_val(&self, hasher: &mut impl core::hash::Hasher, offset_of: &mut usize) {
        Self::align_hash(hasher, offset_of);
    }
}

/// A function providing a reasonable default
/// implementation of [`AlignHash::align_hash`] for basic sized types.
pub(crate) fn std_align_hash<T: ZeroCopy>(
    hasher: &mut impl core::hash::Hasher,
    offset_of: &mut usize,
) {
    let padding = pad_align_to(*offset_of, core::mem::align_of::<T>());
    padding.hash(hasher);
    core::mem::size_of::<T>().hash(hasher);
    *offset_of += padding;
    *offset_of += core::mem::size_of::<T>();
}

/// A trait providing the desired alignment of zero-copy types in serialized
/// data.
///
/// We use the value returned by [`PadTo::pad_to`] to generate padding
/// before storing a zero-copy type. Note that this is different from the
/// padding used to align the same type inside a struct, which is not under our
/// control and is given by [`core::mem::align_of`].
///
/// The alignment returned by this function is computed by maximizing the
/// alignment required by the type itself (i.e., [`core::mem::align_of`]) and
/// the [`PadTo::pad_to`] of its fields; moreover, [`PadTo::pad_to`] of
/// primitive types is defined using the size, rather than the value returned by
/// [`core::mem::align_of`]. In this way we increase interoperability between
/// architectures with different alignment requirements for the same types
/// (e.g., 4 or 8 bytes for `u64`).
///
/// By maximizing with [`core::mem::align_of`] we ensure that we provide
/// sufficient alignment in case the attribute `repr(align(N))` was specified.
///
/// To know the alignment necessary to ε-copy deserialize a type, use the method
/// [`DeserInner::eps_align_of`].
///
/// Deep-copy types do not need to implement [`PadTo`].
///
/// [`DeserInner::eps_align_of`]: crate::deser::DeserInner::eps_align_of
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not zero-copy, as it does not implement `PadTo`, so it cannot be the type of a field of a zero-copy type",
    label = "`{Self}` does not implement `PadTo`",
    note = "types deriving `Epserde` are zero-copy only if they are declared as such with `#[epserde(zero_copy)]`; `Option`, `Vec`, and `String` are always deep-copy",
    note = "if `{Self}` is deep-copy, a type with a field of type `{Self}` must be deep-copy, too",
    note = "if `{Self}` is a type parameter, restrict it with `ZeroCopy`"
)]
pub trait PadTo: Sized {
    /// Returns the alignment (in bytes) to which this type must be padded in
    /// serialized data; the value `0` (used by zero-sized types such as
    /// [`PhantomData`] that store nothing) imposes no alignment.
    ///
    /// The returned value must be zero or a power of two.
    ///
    /// [`PhantomData`]: core::marker::PhantomData
    fn pad_to() -> usize;
}
