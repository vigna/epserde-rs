/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Serialization traits and types.
//!
//! [`Serialize`] is the main serialization trait, providing the safe method
//! [`serialize_checked`] and the unsafe method [`serialize_unchecked`], which
//! serialize the type into a generic [`WriteNoStd`] backend. The methods
//! [`serialize_with_schema_checked`] and [`serialize_with_schema_unchecked`]
//! additionally return a [`Schema`] describing the data that has been written.
//! The implementation of this trait is based on [`SerInner`], which is
//! automatically derived with `#[derive(Epserde)]`.
//!
//! [`serialize_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_checked
//! [`serialize_unchecked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_unchecked
//! [`serialize_with_schema_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema_checked
//! [`serialize_with_schema_unchecked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema_unchecked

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

#[cfg(feature = "checked")]
use crate::checked::Checkable;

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
    /// [`Serialize::store_checked`] or [`Serialize::store_unchecked`] could not
    /// open the provided file.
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
/// Serialization methods come in two families, which use the same format:
///
/// - the _checked_ methods, whose names end with `_checked`, are safe, and are
///   available with the feature `checked` for types implementing [`Checkable`]
///   (see the [`checked`] module);
///
/// - the _unchecked_ methods, whose names end with `_unchecked`, are available
///   for all types, but they are unsafe.
///
/// A checked method and its unchecked version perform the same operations, so
/// they write the same bytes, at the same speed: there is nothing to validate
/// during serialization. The checked methods are safe because the
/// implementation of [`Checkable`] guarantees that the serialization code is
/// sound; moreover, they check at compile time the assertions of the attributes
/// of the types involved (see the [assertions] section of the [`checked`]
/// module). The unchecked methods are useful for types not implementing
/// [`Checkable`], or when the feature `checked` is not enabled.
///
/// For example, [`serialize_checked`] serializes to a backend, and the
/// convenience method [`store_checked`] serializes to a file.
///
/// # Serializing several structures
///
/// You can serialize several structures to the same backend, one after the
/// other, as the serialized form of each structure is self-contained. If you
/// want to ε-copy deserialize them in place, however, before serializing each
/// structure you must pad the backend to a multiple of the value returned by
/// [`eps_align_of`] on its type: see the [example] in the crate documentation.
///
/// # Safety
///
/// The unchecked methods are unsafe, as they can be used also on types with
/// hand-written serialization code not implementing [`Checkable`]: if the code
/// is not sound, or if it writes uninitialized bytes (e.g., because a
/// hand-written implementation of [`CopyType`] for a zero-copy type with
/// padding does not define [`CopyType::NO_PADDING`]), the result is undefined
/// behavior.
///
/// The standard types, and the types deriving [`Epserde`] whose fields are of
/// such types, contain no such code. In particular, the padding bytes of
/// zero-copy types, which are uninitialized, are written as zeros:
///
/// ```
/// use epserde::{ser::Serialize, Epserde};
///
/// #[derive(Clone,Copy,Epserde)]
/// #[repr(C)]
/// #[repr(align(8))]
/// #[epserde(zero_copy)]
/// struct Example(u8);
///
/// let value = [Example(1), Example(2)];
///
/// let mut bytes = vec![];
/// // SAFETY: the type has a derived implementation
/// unsafe { value.serialize_unchecked(&mut bytes).unwrap(); }
///
/// assert!(bytes.ends_with(&[1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]));
/// ```
///
/// Types implementing [`Checkable`] can be serialized safely using the checked
/// methods.
///
/// Copying the values of types with padding makes their serialization slower:
/// see the [padding] section of the [`checked`] module.
///
/// [`CopyType`]: crate::traits::CopyType
/// [`CopyType::NO_PADDING`]: crate::traits::CopyType::NO_PADDING
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [padding]: https://docs.rs/epserde/latest/epserde/checked/index.html#structures-with-padding
/// [`Checkable`]: https://docs.rs/epserde/latest/epserde/checked/trait.Checkable.html
/// [`checked`]: https://docs.rs/epserde/latest/epserde/checked/index.html
/// [assertions]: https://docs.rs/epserde/latest/epserde/checked/index.html#assertions
/// [`eps_align_of`]: crate::deser::DeserInner::eps_align_of
/// [example]: https://docs.rs/epserde/latest/epserde/index.html#example-several-structures-in-the-same-file
/// [`serialize_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_checked
/// [`store_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store_checked
/// [`Serialize::store_unchecked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store_unchecked
pub trait Serialize {
    /// Serializes the type using the given backend, returning the number of
    /// bytes written.
    ///
    /// This method writes the same bytes as [`serialize_checked`], at the same
    /// speed, but it can be used also with types not implementing
    /// [`Checkable`].
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`serialize_checked`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_checked
    /// [`Checkable`]: https://docs.rs/epserde/latest/epserde/checked/trait.Checkable.html
    /// [trait documentation]: Serialize
    #[allow(deprecated)]
    unsafe fn serialize_unchecked(&self, backend: &mut impl WriteNoStd) -> Result<usize> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { self.serialize(backend) }
    }

    /// Serializes the type using the given backend and return a [schema]
    /// describing the data that has been written.
    ///
    /// This method is mainly useful for debugging and to check cross-language
    /// interoperability.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [schema]: Schema
    /// [trait documentation]: Serialize
    #[allow(deprecated)]
    unsafe fn serialize_with_schema_unchecked(
        &self,
        backend: &mut impl WriteNoStd,
    ) -> Result<Schema> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { self.serialize_with_schema(backend) }
    }

    /// Serializes the type using the given [`WriteWithNames`].
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [trait documentation]: Serialize
    unsafe fn ser_on_field_write(&self, backend: &mut impl WriteWithNames) -> Result<()>;

    /// Convenience method to serialize to a file.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [trait documentation]: Serialize
    #[cfg(feature = "std")]
    #[allow(deprecated)]
    unsafe fn store_unchecked(&self, path: impl AsRef<Path>) -> Result<()> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { self.store(path) }
    }

    /// Safely serializes the type using the given backend, returning the
    /// number of bytes written.
    ///
    /// This is the checked version of [`serialize_unchecked`]: it writes the
    /// same bytes, at the same speed, but it is safe, as the implementation of
    /// [`Checkable`] guarantees that the serialization code is sound. Moreover,
    /// it checks at compile time the [assertions] of the attributes of the
    /// types involved. See the [`checked`] module for more details.
    ///
    /// [`serialize_unchecked`]: Self::serialize_unchecked
    /// [assertions]: crate::checked#assertions
    /// [`checked`]: crate::checked
    #[cfg(feature = "checked")]
    fn serialize_checked(&self, backend: &mut impl WriteNoStd) -> Result<usize>
    where
        Self: Checkable,
    {
        const { <Self as Checkable>::ASSERTIONS };
        // SAFETY: Checkable types write only initialized bytes
        unsafe { self.serialize_unchecked(backend) }
    }

    /// Safely serializes the type using the given backend and returns a
    /// [schema] describing the data that has been written.
    ///
    /// This is the checked version of [`serialize_with_schema_unchecked`]: see
    /// the [`checked`] module.
    ///
    /// [schema]: Schema
    /// [`serialize_with_schema_unchecked`]: Self::serialize_with_schema_unchecked
    /// [`checked`]: crate::checked
    #[cfg(feature = "checked")]
    fn serialize_with_schema_checked(&self, backend: &mut impl WriteNoStd) -> Result<Schema>
    where
        Self: Checkable,
    {
        const { <Self as Checkable>::ASSERTIONS };
        // SAFETY: Checkable types write only initialized bytes
        unsafe { self.serialize_with_schema_unchecked(backend) }
    }

    /// Convenience method to safely serialize to a file.
    ///
    /// This is the checked version of [`store_unchecked`]: see the [`checked`]
    /// module.
    ///
    /// [`store_unchecked`]: Self::store_unchecked
    /// [`checked`]: crate::checked
    #[cfg(all(feature = "checked", feature = "std"))]
    fn store_checked(&self, path: impl AsRef<Path>) -> Result<()>
    where
        Self: Checkable,
    {
        let file = std::fs::File::create(path).map_err(Error::FileOpenError)?;
        let mut buf_writer = BufWriter::new(file);
        self.serialize_checked(&mut buf_writer)?;
        // The errors of the last write would be ignored when dropping the
        // writer, and a hand-written implementation might not flush
        WriteNoStd::flush(&mut buf_writer)
    }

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
    note = "types deriving `Epserde` implement `SerInner` and `DeserInner`; the standard types supported by ε-serde implement them when their type parameters do"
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
    /// panic. It is also used by the derive macros to decide whether to suggest
    /// declaring a struct as zero-copy.
    const IS_ZERO_COPY: bool;

    /// Serializes this structure using the given backend.
    ///
    /// # Safety
    ///
    /// See the documentation of [`Serialize`].
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> Result<()>;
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
/// [`SerInner`], but having the bound here instead gives us more flexibility
/// and makes the implementation of [`Owned`] easier.
///
/// [writes a header]: write_header
/// [`SerType`]: SerInner::SerType
/// [`Owned`]: crate::deser::Owned
impl<T: SerInner<SerType: TypeHash + AlignHash>> Serialize for T {
    unsafe fn ser_on_field_write(&self, backend: &mut impl WriteWithNames) -> Result<()> {
        write_header::<SerType<Self>>(backend)?;
        unsafe { backend.write("ROOT", self) }?;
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
    // SAFETY (for all the unsafe blocks in this function): the header
    // contains only primitive values and a str, whose memory representation
    // has no padding, so the uninitialized-bytes hazard that makes write
    // unsafe cannot arise; this is why this function can be safe.
    unsafe { backend.write("MAGIC", &MAGIC) }?;
    unsafe { backend.write("VERSION_MAJOR", &VERSION.0) }?;
    unsafe { backend.write("VERSION_MINOR", &VERSION.1) }?;
    unsafe { backend.write("USIZE_SIZE", &(core::mem::size_of::<usize>() as u8)) }?;

    let (type_hash, align_hash) = header_hashes::<S>();
    unsafe { backend.write("TYPE_HASH", &type_hash) }?;
    unsafe { backend.write("ALIGN_HASH", &align_hash) }?;
    unsafe { backend.write("TYPE_NAME", &core::any::type_name::<S>()) }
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
    /// # Safety
    ///
    /// See the documentation of [`Serialize`].
    unsafe fn _ser_inner(&self, backend: &mut impl WriteWithNames) -> Result<()>;
}
