/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Serialization traits and types.
//!
//! [`Serialize`] is the main serialization trait. The method
//! [`serialize`] serializes the type into a generic [`WriteNoStd`]
//! backend, and, with the feature `schema`, the method
//! [`serialize_with_schema`] additionally returns a [`Schema`] describing
//! the data that has been written. The implementation of this trait is based on
//! [`SerInner`], which is automatically derived with `#[derive(Epserde)]`.
//!
//! [`serialize`]: crate::ser::Serialize::serialize
//! [`serialize_with_schema`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema
//! [`Schema`]: https://docs.rs/epserde/latest/epserde/ser/struct.Schema.html

use crate::traits::*;
use crate::*;

#[cfg(feature = "schema")]
mod schema;
#[cfg(feature = "schema")]
pub use schema::*;
mod write_with_names;
pub use write_with_names::*;
pub mod helpers;
mod write;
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
    /// A convenience method (e.g., [`Serialize::store`]) could not open
    /// the provided file.
    ///
    /// [`Serialize::store`]: crate::ser::Serialize::store
    #[cfg(feature = "std")]
    #[error("error opening file {} during ε-serde serialization: {source}", path.display())]
    FileOpenError {
        /// The path of the file.
        path: std::path::PathBuf,
        /// The error returned by the operating system.
        #[source]
        source: std::io::Error,
    },
    /// The underlying [`std::io::Write`] returned an I/O error.
    #[cfg(feature = "std")]
    #[error("I/O error during ε-serde serialization: {0}")]
    IoError(#[source] std::io::Error),
    /// The position of the writer would overflow `usize`, or the underlying
    /// writer could not complete a write in a `no_std` build (e.g., an
    /// [`AlignedCursor`] reached the `usize::MAX` length limit).
    ///
    /// When the `std` feature is enabled, failures of the underlying writer are
    /// reported through [`IoError`] (in the example above, as an
    /// [`InvalidInput`] error).
    ///
    /// [`AlignedCursor`]: crate::utils::AlignedCursor
    /// [`IoError`]: https://docs.rs/epserde/latest/epserde/ser/enum.Error.html#variant.IoError
    /// [`InvalidInput`]: https://doc.rust-lang.org/std/io/enum.ErrorKind.html#variant.InvalidInput
    #[error("write error during ε-serde serialization")]
    WriteError,
    /// The declared length of an iterator did not match
    /// the actual length.
    ///
    /// Note that when an iterator yields more items than its declared length,
    /// serialization stops without writing the excess items (one of which is
    /// consumed to detect the mismatch), so `actual` is just a lower bound
    /// (the declared length plus one).
    #[error(
        "iterator length mismatch during ε-serde serialization: expected {expected} items, got {actual}"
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
        "cannot serialize an exhausted `RangeInclusive`, as deserialization cannot reconstruct it"
    )]
    ExhaustedRange,
    /// A [`SerIter`] can be serialized only once, as serialization consumes
    /// its iterator.
    ///
    /// [`SerIter`]: crate::impls::iter::SerIter
    #[error(
        "cannot serialize a `SerIter` a second time, as the first serialization consumed its iterator"
    )]
    IteratorConsumed,
}

/// Main serialization trait. It is separated from [`SerInner`] to prevent users
/// from modifying its behavior, and to hide internal serialization methods: all
/// its methods are provided, and its only implementation is a blanket one.
///
/// The main method is [`serialize`], which serializes to a backend. The
/// convenience method [`store`] serializes to a file, and, with the feature
/// `schema`, [`serialize_with_schema`] also returns a description of the data
/// that has been written.
///
/// ε-serde supports many [standard types]; you can make your own types
/// serializable with the [`Epserde`] derive macro, which can be controlled by a
/// number of [attributes](#attributes).
///
/// The methods are safe: the serialization code of ε-serde writes only
/// initialized bytes (see [below](#padding)). They also evaluate at compile
/// time the [assertions] made by the [attributes](#attributes) of the types
/// involved, so using them on an instantiation of a generic type violating its
/// attributes is a compile-time error.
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
/// - `#[epserde(phantom(T, ...))]` declares that the listed type parameters
///   are [phantom], so they need not be serializable;
///
/// - `#[epserde(bound(ser = "..."))]` adds [trait bounds] to the
///   implementation.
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
/// value.serialize(&mut cursor)?;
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
/// # Errors
///
/// The methods return an [`anyhow::Error`], which contains a stack trace if
/// [backtraces are enabled]. The [`Error`] describing what happened can be
/// recovered with [`downcast_ref`]:
///
/// ```
/// # #[cfg(feature = "std")]
/// # {
/// use epserde::prelude::*;
/// use epserde::ser;
///
/// let error = 42_u64.store("/missing/directory/file").unwrap_err();
///
/// assert!(matches!(
///     error.downcast_ref::<ser::Error>(),
///     Some(ser::Error::FileOpenError { .. })
/// ));
/// # }
/// ```
///
/// # Serializing several structures
///
/// You can serialize several structures to the same backend, one after the
/// other, as the serialized form of each structure is self-contained. If you
/// want to ε-copy deserialize them in place, however, before serializing each
/// structure you must pad the backend to a multiple of the constant
/// [`EPS_ALIGN_OF`] of its type: see the [example] in the crate documentation.
///
/// [`serialize`]: Self::serialize
/// [`store`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.store
/// [`serialize_with_schema`]: https://docs.rs/epserde/latest/epserde/ser/trait.Serialize.html#method.serialize_with_schema
/// [`checked`]: crate::checked
/// [assertions]: crate::checked#assertions
/// [padding]: crate::checked#structures-with-padding
/// [standard types]: crate::impls
/// [complete list]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
/// [zero-copy]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#zero-copy-and-deep-copy-types
/// [trait bounds]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-bound-type-level-attribute
/// [phantom]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-phantom-type-level-attribute
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`EPS_ALIGN_OF`]: crate::deser::DeserEpsInner::EPS_ALIGN_OF
/// [example]: crate#several-structures-in-the-same-file
/// [backtraces are enabled]: https://doc.rust-lang.org/std/backtrace/index.html#environment-variables
/// [`downcast_ref`]: anyhow::Error::downcast_ref
pub trait Serialize: Sized + SerInner<SerType: TypeHash + AlignHash> {
    /// Serializes the type using the given backend, returning the number of
    /// bytes written.
    ///
    /// The backend is flushed at the end of serialization.
    ///
    /// This method checks at compile time the [assertions] of the attributes
    /// of the types involved. See the [`checked`] module for more details.
    ///
    /// [assertions]: crate::checked#assertions
    /// [`checked`]: crate::checked
    fn serialize(&self, backend: &mut impl WriteNoStd) -> anyhow::Result<usize> {
        const { <Self as SerInner>::ASSERTIONS };
        let mut write_with_pos = WriterWithPos::new(backend);
        ser_on_field_write(self, &mut write_with_pos)?;
        Ok(write_with_pos.pos())
    }

    /// Serializes the type using the given backend and returns a [schema]
    /// describing the data that has been written.
    ///
    /// The backend is flushed at the end of serialization.
    ///
    /// This method is mainly useful for debugging and to check cross-language
    /// interoperability.
    ///
    /// [schema]: Schema
    #[cfg(feature = "schema")]
    fn serialize_with_schema(&self, backend: &mut impl WriteNoStd) -> anyhow::Result<Schema> {
        const { <Self as SerInner>::ASSERTIONS };
        let mut writer_with_pos = WriterWithPos::new(backend);
        let mut schema_writer = SchemaWriter::new(&mut writer_with_pos);
        ser_on_field_write(self, &mut schema_writer)?;
        Ok(schema_writer.schema)
    }

    /// Convenience method to serialize to a file, returning the number of
    /// bytes written.
    ///
    /// The file is created, or truncated if it exists, and written through a
    /// [`BufWriter`]. If the file cannot be created, the method returns a
    /// [`FileOpenError`] containing its path.
    ///
    /// [`BufWriter`]: std::io::BufWriter
    /// [`FileOpenError`]: Error::FileOpenError
    #[cfg(feature = "std")]
    fn store(&self, path: impl AsRef<Path>) -> anyhow::Result<usize> {
        let path = path.as_ref();
        let file = std::fs::File::create(path).map_err(|source| Error::FileOpenError {
            path: path.to_path_buf(),
            source,
        })?;
        let mut buf_writer = BufWriter::new(file);
        // The method flushes the writer, so no error is ignored when dropping
        // it
        self.serialize(&mut buf_writer)
    }
}

/// Inner trait to implement serialization of a type. This trait exists
/// to separate the user-facing [`Serialize`] trait from the low-level
/// serialization mechanism of [`SerInner::_ser_inner`]. Moreover,
/// it makes it possible to behave slightly differently at the top
/// of the recursion tree (e.g., to write the endianness marker).
///
/// The user should not implement this trait directly, but rather derive it.
/// Hand-written implementations define the constants of the trait with the
/// macro [`chain_constants!`] (see the section [hand-written code] of the
/// module `checked`).
///
/// [`chain_constants!`]: crate::chain_constants
/// [hand-written code]: crate::checked#hand-written-code
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be serialized by ε-serde, as it does not implement `SerInner`",
    label = "`{Self}` does not implement `SerInner`",
    note = "types deriving `Epserde` implement `SerInner`; the standard types supported by ε-serde implement it when their type parameters do"
)]
pub trait SerInner {
    /// The type whose [`TypeHash`] and [`AlignHash`] are written in the header
    /// of the serialized data: it is the type itself with vectors, slices, and
    /// [`SerIter`] normalized to boxed slices, strings normalized to
    /// `Box<str>`, and references and smart pointers such as [`Rc`] erased.
    ///
    /// For a type deriving `Epserde` the normalization and the erasure happen
    /// in the type parameters only, so this type is an approximation of the
    /// serialization type, which is normalized also in the types of the
    /// fields: the hashes are those of the serialization type.
    ///
    /// [`Rc`]: https://doc.rust-lang.org/alloc/rc/struct.Rc.html
    /// [`SerIter`]: crate::impls::iter::SerIter
    type SerType;
    /// Whether the type is zero-copy.
    ///
    /// The derive macros use this constant to report at compile time types that
    /// could be zero-copy, as all their fields are, but have not been declared
    /// as such. It has no other effect.
    const IS_ZERO_COPY: bool = false;

    /// Whether the zero-copy types involved have no padding, so that
    /// serialization writes their values directly, without copying them to
    /// replace padding bytes with zeros.
    ///
    /// The value is the conjunction of the constants of the types involved;
    /// for zero-copy types, it must be the same as that of
    /// [`ZeroCopy::NO_PADDING_BYTES`], which concerns only the bytes of the
    /// type itself. See the [module documentation].
    ///
    /// [module documentation]: crate::checked#structures-with-padding
    /// [`ZeroCopy::NO_PADDING_BYTES`]: crate::traits::ZeroCopy::NO_PADDING_BYTES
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
    /// The serialization methods and the checked deserialization methods
    /// evaluate this constant. The [`Epserde`] derive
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

/// Blanket implementation that prevents the user from overriding the
/// methods in [`Serialize`].
///
/// # Implementation Notes
///
/// Note the bound on the [`SerType`] of `T`: we need to be able to compute type
/// and alignment hashes for it. We could bound it in the definition of
/// [`SerInner`], but having the bound here instead gives us more flexibility.
///
/// [`SerType`]: SerInner::SerType
impl<T: SerInner<SerType: TypeHash + AlignHash>> Serialize for T {}

/// Serializes a value using the given [`WriteWithNames`]: [writes a header]
/// containing a magic cookie, some hashes and debug information, and then
/// delegates to [`WriteWithNames::write`].
///
/// [writes a header]: __write_header
// Without the attribute the code serializing the value might not be inlined in
// that of the caller, which makes the serialization of small values slower
#[inline(always)]
fn ser_on_field_write<T: SerInner<SerType: TypeHash + AlignHash>>(
    value: &T,
    backend: &mut impl WriteWithNames,
) -> Result<()> {
    __write_header::<SerType<T>>(backend)?;
    backend.write("ROOT", value)?;
    backend.flush()
}

/// Writes the header. Used by the tests of ε-serde.
///
/// Note that `S` must be the [`SerType`] associated with the serializing type,
/// not the serializing type itself: callers pass [`SerType<Self>`], so the
/// header hashes are computed on the serialization type.
///
/// Must be kept in sync with [`crate::deser::__check_header`].
///
/// [`SerType<Self>`]: SerType
#[doc(hidden)]
pub fn __write_header<S: TypeHash + AlignHash>(backend: &mut impl WriteWithNames) -> Result<()> {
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
        const NO_PADDING: bool = <$ty as $crate::traits::ZeroCopy>::NO_PADDING_BYTES;
        const NO_BIT_SCAN: bool = <$ty as $crate::traits::ZeroCopy>::ANY_BITS;
        const NO_UTF8_SCAN: bool = <$ty as $crate::ser::SerInner>::NO_UTF8_SCAN;
        const ASSERTIONS: () = $crate::checked::__chain_assertions::<$ty>();
    };
}
pub(crate) use zero_seq_constants;
