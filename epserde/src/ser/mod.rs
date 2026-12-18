/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Serialization traits and types.
//!
//! [`Serialize`] is the main serialization trait. The method
//! [`serialize_checked`] serializes the type into a generic [`WriteNoStd`]
//! backend, and the method [`serialize_with_schema_checked`] additionally
//! returns a [`Schema`] describing the data that has been written; both have an
//! [unchecked version]. The implementation of this trait is based on
//! [`SerInner`], which is automatically derived with `#[derive(Epserde)]`.
//!
//! [`serialize_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_checked
//! [`serialize_with_schema_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema_checked
//! [unchecked version]: Serialize#unchecked-serialization

use crate::traits::*;
use crate::*;

pub mod write_with_names;
pub use write_with_names::*;
pub mod helpers;
pub use helpers::*;
pub mod write;
pub use write::*;

#[cfg(feature = "std")]
use std::{io::BufWriter, path::Path};

/// The result type for serialization, using the serialization [`Error`].
pub type Result<T> = core::result::Result<T, Error>;

/// A shorthand for [`<T as SerInner>::SerType`].
///
/// [`<T as SerInner>::SerType`]: SerInner::SerType
pub type SerType<T> = <T as SerInner>::SerType;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
/// Errors that can happen during serialization.
pub enum Error {
    /// A convenience method (e.g., [`Serialize::store_checked`]) could not open
    /// the provided file.
    ///
    /// [`Serialize::store_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store_checked
    #[cfg(feature = "std")]
    #[error("Error opening file during ε-serde serialization: {0}")]
    FileOpenError(#[source] std::io::Error),
    /// The underlying [`std::io::Write`] returned an I/O error.
    #[cfg(feature = "std")]
    #[error("I/O error during ε-serde serialization: {0}")]
    IoError(#[source] std::io::Error),
    /// The underlying writer could not complete a write (e.g., an
    /// [`AlignedCursor`] reached the `usize::MAX` length limit in a `no_std`
    /// build).
    ///
    /// When the `std` feature is enabled, writers report their failures
    /// through [`IoError`] instead (in the example above, as
    /// an [`InvalidInput`] error).
    ///
    /// [`AlignedCursor`]: crate::utils::AlignedCursor
    /// [`IoError`]: https://docs.rs/epserde/latest/epserde/ser/enum.Error.html#variant.IoError
    /// [`InvalidInput`]: https://doc.rust-lang.org/std/io/enum.ErrorKind.html#variant.InvalidInput
    #[error("Write error during ε-serde serialization")]
    WriteError,
    /// The declared length of an iterator did not match
    /// the actual length.
    ///
    /// Note that when an iterator yields more items than its declared length,
    /// serialization stops without writing the excess items (one of which is
    /// consumed to detect the mismatch), so `actual` is just a lower bound
    /// (the declared length plus one).
    #[error(
        "Iterator length mismatch during ε-serde serialization: expected {expected} items, got {actual}"
    )]
    IteratorLengthMismatch {
        /// The number of items actually yielded by the iterator (a lower
        /// bound when the iterator yields more items than declared).
        actual: usize,
        /// The length declared by the iterator.
        expected: usize,
    },
    /// An exhausted [`RangeInclusive`] cannot be serialized, as
    /// deserialization cannot reconstruct it.
    ///
    /// [`RangeInclusive`]: core::ops::RangeInclusive
    #[error(
        "Cannot serialize an exhausted RangeInclusive, as deserialization cannot reconstruct it"
    )]
    ExhaustedRange,
}

/// Main serialization trait. It is separated from [`SerInner`] to prevent users
/// from modifying its behavior, and to hide internal serialization methods.
///
/// The main method is [`serialize_checked`], which serializes to a backend. The
/// convenience method [`store_checked`] serializes to a file, and
/// [`serialize_with_schema_checked`] also returns a description of the data
/// that has been written.
///
/// ε-serde supports many [standard types]; you can make your own types
/// serializable with the [`Epserde`] derive macro, which can be controlled by a
/// number of [attributes](#attributes).
///
/// # Checked serialization
///
/// The methods above are _checked_, that is, they are safe: the serialization
/// code of ε-serde writes only initialized bytes (see [below](#padding)).
///
/// The checked methods also evaluate at compile time the [assertions] made by
/// the [attributes](#attributes) of the types involved, so using them on an
/// instantiation of a generic type violating its attributes is a compile-time
/// error.
///
/// # Unchecked serialization
///
/// Each checked method has an _unchecked_ version, whose name ends with
/// `_unchecked` (e.g., [`serialize_unchecked`]), which is unsafe (see
/// [below](#safety)). As there is nothing to validate during serialization, a
/// checked method and its unchecked version write the same bytes, at the same
/// speed.
///
/// The methods without a suffix (e.g., `serialize`) are deprecated aliases of
/// the unchecked methods.
///
/// # Attributes
///
/// The following attributes of the [`Epserde`] derive macro are related to
/// serialization (see the [complete list]):
///
/// - `#[epserde(zero_copy)]` declares that a type is [zero-copy], so its
///   instances, and slices of them, are serialized as a sequence of bytes;
///   `#[epserde(deep_copy)]` declares that a type is serialized field by field,
///   even if it could be zero-copy;
///
/// - `#[epserde(no_padding)]` [asserts][assertions] that a type has no padding,
///   so its values are serialized without copying them (see [below](#padding));
///
/// - `#[epserde(bound(ser = "..."))]` adds [trait bounds] to the implementation.
///
/// # Padding
///
/// The padding bytes of zero-copy types, which are uninitialized, are written
/// as zeros:
///
/// ```
/// # #[cfg(feature = "derive")]
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use epserde::prelude::*;
///
/// #[derive(Epserde, Clone, Copy)]
/// #[repr(C)]
/// #[repr(align(8))]
/// #[epserde(zero_copy)]
/// struct Example(u8);
///
/// let value = [Example(1), Example(2)];
///
/// let mut cursor = <AlignedCursor>::new();
/// value.serialize_checked(&mut cursor)?;
///
/// assert!(
///     cursor
///         .as_bytes()
///         .ends_with(&[1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0])
/// );
/// # Ok(())
/// # }
/// # #[cfg(not(feature = "derive"))]
/// # fn main() {}
/// ```
///
/// Copying the values of types with padding makes their serialization slower:
/// see the [padding] section of the [`checked`] module.
///
/// # Serializing several structures
///
/// You can serialize several structures to the same backend, one after the
/// other, as the serialized form of each structure is self-contained. If you
/// want to ε-copy deserialize them in place, however, before serializing each
/// structure you must pad the backend to a multiple of the constant
/// [`EPS_ALIGN_OF`] of its type: see the [example] in the crate documentation.
///
/// # Safety
///
/// The unchecked methods are unsafe, as they can be used also on types with a
/// hand-written implementation of this trait: if its code
/// is not sound, or if it writes uninitialized bytes (e.g., because a
/// hand-written implementation of [`CopyType`] for a zero-copy type with
/// padding does not define [`CopyType::NO_PADDING`]), the result is undefined
/// behavior.
///
/// The standard types, and the types deriving [`Epserde`] whose fields are of
/// such types, contain no such code.
///
/// [`serialize_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_checked
/// [`store_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store_checked
/// [`serialize_with_schema_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema_checked
/// [`serialize_unchecked`]: Self::serialize_unchecked
/// [`checked`]: https://docs.rs/epserde/latest/epserde/checked/index.html
/// [assertions]: https://docs.rs/epserde/latest/epserde/checked/index.html#assertions
/// [padding]: https://docs.rs/epserde/latest/epserde/checked/index.html#structures-with-padding
/// [standard types]: crate::impls
/// [complete list]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
/// [zero-copy]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#zero-copy-and-deep-copy-types
/// [trait bounds]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-bound-type-level-attribute
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`CopyType`]: crate::traits::CopyType
/// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
/// [`EPS_ALIGN_OF`]: crate::deser::DeserEpsInner::EPS_ALIGN_OF
/// [example]: https://docs.rs/epserde/latest/epserde/index.html#example-several-structures-in-the-same-file
pub trait Serialize: SerInner {
    /// Serializes the type using the given backend, returning the number of
    /// bytes written.
    ///
    /// This method checks at compile time the [assertions] of the attributes
    /// of the types involved. See the [`checked`] module for more details.
    ///
    /// There is also an [unchecked version] of this method.
    ///
    /// [assertions]: crate::checked#assertions
    /// [`checked`]: crate::checked
    /// [unchecked version]: Self::serialize_unchecked
    fn serialize_checked(&self, backend: &mut impl WriteNoStd) -> Result<usize> {
        const { <Self as SerInner>::ASSERTIONS };
        // SAFETY: the serialization code writes only initialized bytes
        unsafe { self.serialize_unchecked(backend) }
    }

    /// Serializes the type using the given backend and returns a [schema]
    /// describing the data that has been written.
    ///
    /// This method is mainly useful for debugging and to check cross-language
    /// interoperability.
    ///
    /// [schema]: Schema
    fn serialize_with_schema_checked(&self, backend: &mut impl WriteNoStd) -> Result<Schema> {
        const { <Self as SerInner>::ASSERTIONS };
        // SAFETY: the serialization code writes only initialized bytes
        unsafe { self.serialize_with_schema_unchecked(backend) }
    }

    /// Convenience method to serialize to a file.
    #[cfg(feature = "std")]
    fn store_checked(&self, path: impl AsRef<Path>) -> Result<()> {
        let file = std::fs::File::create(path).map_err(Error::FileOpenError)?;
        let mut buf_writer = BufWriter::new(file);
        self.serialize_checked(&mut buf_writer)?;
        // The errors of the last write would be ignored when dropping the
        // writer, and a hand-written implementation might not flush
        WriteNoStd::flush(&mut buf_writer)
    }

    /// Unchecked version of [`serialize_checked`].
    ///
    /// This method writes the same bytes, at the same speed.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`serialize_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_checked
    /// [trait documentation]: Serialize#safety
    #[allow(deprecated)]
    unsafe fn serialize_unchecked(&self, backend: &mut impl WriteNoStd) -> Result<usize> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { self.serialize(backend) }
    }

    /// Unchecked version of [`serialize_with_schema_checked`].
    ///
    /// This method writes the same bytes, at the same speed.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`serialize_with_schema_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema_checked
    /// [trait documentation]: Serialize#safety
    #[allow(deprecated)]
    unsafe fn serialize_with_schema_unchecked(
        &self,
        backend: &mut impl WriteNoStd,
    ) -> Result<Schema> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { self.serialize_with_schema(backend) }
    }

    /// Unchecked version of [`store_checked`].
    ///
    /// This method writes the same bytes, at the same speed.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`store_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store_checked
    /// [trait documentation]: Serialize#safety
    #[cfg(feature = "std")]
    #[allow(deprecated)]
    unsafe fn store_unchecked(&self, path: impl AsRef<Path>) -> Result<()> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { self.store(path) }
    }

    /// Serializes the type using the given [`WriteWithNames`].
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [trait documentation]: Serialize#safety
    unsafe fn ser_on_field_write(&self, backend: &mut impl WriteWithNames) -> Result<()>;

    /// Deprecated alias of [`serialize_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`serialize_unchecked`].
    ///
    /// [`serialize_unchecked`]: Self::serialize_unchecked
    #[deprecated(
        since = "0.13.3",
        note = "use `serialize_checked` or `serialize_unchecked` instead"
    )]
    unsafe fn serialize(&self, backend: &mut impl WriteNoStd) -> Result<usize> {
        let mut write_with_pos = WriterWithPos::new(backend);
        unsafe { self.ser_on_field_write(&mut write_with_pos) }?;
        Ok(write_with_pos.pos())
    }

    /// Deprecated alias of [`serialize_with_schema_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`serialize_with_schema_unchecked`].
    ///
    /// [`serialize_with_schema_unchecked`]: Self::serialize_with_schema_unchecked
    #[deprecated(
        since = "0.13.3",
        note = "use `serialize_with_schema_checked` or `serialize_with_schema_unchecked` instead"
    )]
    unsafe fn serialize_with_schema(&self, backend: &mut impl WriteNoStd) -> Result<Schema> {
        let mut writer_with_pos = WriterWithPos::new(backend);
        let mut schema_writer = SchemaWriter::new(&mut writer_with_pos);
        unsafe { self.ser_on_field_write(&mut schema_writer) }?;
        Ok(schema_writer.schema)
    }

    /// Deprecated alias of [`store_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`store_unchecked`].
    ///
    /// [`store_unchecked`]: Self::store_unchecked
    #[cfg(feature = "std")]
    #[deprecated(
        since = "0.13.3",
        note = "use `store_checked` or `store_unchecked` instead"
    )]
    unsafe fn store(&self, path: impl AsRef<Path>) -> Result<()> {
        let file = std::fs::File::create(path).map_err(Error::FileOpenError)?;
        let mut buf_writer = BufWriter::new(file);
        unsafe { self.serialize_unchecked(&mut buf_writer)? };
        // The errors of the last write would be ignored when dropping the
        // writer, and a hand-written implementation might not flush
        WriteNoStd::flush(&mut buf_writer)
    }
}

/// Inner trait to implement serialization of a type. This trait exists
/// to separate the user-facing [`Serialize`] trait from the low-level
/// serialization mechanism of [`SerInner::_ser_inner`]. Moreover,
/// it makes it possible to behave slightly differently at the top
/// of the recursion tree (e.g., to write the endianness marker).
///
/// The user should not implement this trait directly, but rather derive it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be serialized by ε-serde, as it does not implement `SerInner`",
    label = "`{Self}` does not implement `SerInner`",
    note = "types deriving `Epserde` implement `SerInner`; the standard types supported by ε-serde implement it when their type parameters do"
)]
pub trait SerInner {
    /// This is the type whose [`TypeHash`] will be written in the header of the
    /// file. It is defined so that this type hash only depends on the
    /// serialization type.
    type SerType;
    /// Inner constant used by the derive macros to keep track recursively of
    /// whether the type satisfies the conditions for being zero-copy. It is
    /// checked at runtime against the trait implemented by the type, and if a
    /// [`ZeroCopy`] type has this constant set to `false` serialization will
    /// panic. It is also used by the derive macros to report at compile time
    /// types that could be zero-copy, but have not been declared as such.
    const IS_ZERO_COPY: bool;

    /// Whether the zero-copy types involved have no padding, so that
    /// serialization writes their values directly, without copying them to
    /// replace padding bytes with zeros.
    ///
    /// The value is the conjunction of the constants of the types involved; for
    /// zero-copy types, it is the same as that of [`CopyType::NO_PADDING`],
    /// which concerns only the bytes of the type itself.
    /// See the [module documentation].
    ///
    /// [module documentation]: crate::checked#structures-with-padding
    /// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
    const NO_PADDING: bool;

    /// Whether checked deserialization does not validate the elements of
    /// sequences (vectors, boxed slices, or slices) of zero-copy values, that
    /// is, whether the zero-copy element types of the sequences involved accept
    /// every bit pattern.
    ///
    /// The value is the conjunction of the constants of the types involved.
    /// See the [module documentation].
    ///
    /// [module documentation]: crate::checked#linear-time-validation
    const NO_BIT_SCAN: bool;

    /// Whether checked deserialization does not validate strings, that is,
    /// whether it does not check that strings are valid UTF-8.
    ///
    /// The value is the conjunction of the constants of the types involved.
    /// See the [module documentation].
    ///
    /// [module documentation]: crate::checked#linear-time-validation
    const NO_UTF8_SCAN: bool;

    /// A constant whose evaluation asserts at compile time the properties
    /// that the types involved require of their instantiations.
    ///
    /// All checked methods evaluate this constant. The [`Epserde`] derive
    /// macro uses it to assert the properties stated by the attributes
    /// `#[epserde(no_padding)]`, `#[epserde(no_bit_scan)]`, and
    /// `#[epserde(no_utf8_scan)]` on the instantiations of generic types (see
    /// the [module documentation]). The evaluation chains the constants of the
    /// types involved, so that the assertions of nested types are evaluated,
    /// too.
    ///
    /// [module documentation]: crate::checked#assertions
    /// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
    const ASSERTIONS: ();

    /// Serializes this structure using the given backend.
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> Result<()>;
}

/// Blanket implementation that prevents the user from overwriting the
/// methods in [`Serialize`].
///
/// This implementation [writes a header] containing a magic cookie, some hashes
/// and debug information and then delegates to [WriteWithNames::write].
///
/// # Implementation Notes
///
/// Note the bound on the [`SerType`] of `T`: we need to be able to compute type
/// and alignment hashes for it. We could bound it in the definition of
/// [`SerInner`], but having the bound here instead gives us more flexibility.
///
/// [writes a header]: write_header
/// [`SerType`]: SerInner::SerType
impl<T: SerInner<SerType: TypeHash + AlignHash>> Serialize for T {
    unsafe fn ser_on_field_write(&self, backend: &mut impl WriteWithNames) -> Result<()> {
        write_header::<SerType<Self>>(backend)?;
        backend.write("ROOT", self)?;
        backend.flush()
    }
}

/// Writes the header.
///
/// Note that `S` must be the [`SerType`] associated with the serializing type,
/// not the serializing type itself: callers pass [`SerType<Self>`] (see
/// [`Serialize::ser_on_field_write`]), so the header hashes are computed on the
/// serialization type.
///
/// Must be kept in sync with [`crate::deser::check_header`].
///
/// [`SerType<Self>`]: SerType
pub fn write_header<S: TypeHash + AlignHash>(backend: &mut impl WriteWithNames) -> Result<()> {
    backend.write("MAGIC", &MAGIC)?;
    backend.write("VERSION_MAJOR", &VERSION.0)?;
    backend.write("VERSION_MINOR", &VERSION.1)?;
    backend.write("USIZE_SIZE", &(core::mem::size_of::<usize>() as u8))?;

    let (type_hash, align_hash) = header_hashes::<S>();
    backend.write("TYPE_HASH", &type_hash)?;
    backend.write("ALIGN_HASH", &align_hash)?;
    backend.write("TYPE_NAME", &core::any::type_name::<S>())
}

/// A helper trait that makes it possible to implement differently serialization
/// for [`crate::traits::ZeroCopy`] and [`crate::traits::DeepCopy`] types. See
/// [`crate::traits::CopyType`] for more information.
#[diagnostic::on_unimplemented(
    message = "the elements of `{Self}` cannot be serialized by ε-serde, as their type implements neither `ZeroCopy` nor `DeepCopy`",
    label = "the element type of `{Self}` implements neither `ZeroCopy` nor `DeepCopy`",
    note = "the element type must implement `CopyType` (e.g., by deriving `Epserde`), and the other traits required by `ZeroCopy` or `DeepCopy`"
)]
pub trait SerHelper<T: CopySelector> {
    /// The value of [`SerInner::NO_PADDING`].
    const NO_PADDING: bool;
    /// The value of [`SerInner::NO_BIT_SCAN`].
    const NO_BIT_SCAN: bool;
    /// The value of [`SerInner::NO_UTF8_SCAN`].
    const NO_UTF8_SCAN: bool;
    /// The value of [`SerInner::ASSERTIONS`].
    const ASSERTIONS: ();

    /// The implementation of [`SerInner::_ser_inner`].
    fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> Result<()>;
}

/// Defines the constants of [`SerInner`] as those of the implementation of
/// [`SerHelper`] of the given type for the given copy type.
macro_rules! helper_constants {
    ($ty:ty, $copy:ty) => {
        const NO_PADDING: bool = <$ty as $crate::ser::SerHelper<$copy>>::NO_PADDING;
        const NO_BIT_SCAN: bool = <$ty as $crate::ser::SerHelper<$copy>>::NO_BIT_SCAN;
        const NO_UTF8_SCAN: bool = <$ty as $crate::ser::SerHelper<$copy>>::NO_UTF8_SCAN;
        const ASSERTIONS: () = <$ty as $crate::ser::SerHelper<$copy>>::ASSERTIONS;
    };
}
pub(crate) use helper_constants;

/// Defines the constants of [`SerHelper`] for a sequence (a slice or an
/// iterator) of zero-copy elements of the given type: serialization copies the
/// elements if their type has padding, and checked deserialization validates
/// them if their type has invalid bit patterns.
macro_rules! zero_seq_constants {
    ($ty:ty) => {
        const NO_PADDING: bool = <$ty as $crate::traits::CopyType>::NO_PADDING;
        const NO_BIT_SCAN: bool = <$ty as $crate::traits::CopyType>::ANY_BITS;
        const NO_UTF8_SCAN: bool = <$ty as $crate::ser::SerInner>::NO_UTF8_SCAN;
        const ASSERTIONS: () = $crate::checked::__chain_assertions::<$ty>();
    };
}
pub(crate) use zero_seq_constants;
