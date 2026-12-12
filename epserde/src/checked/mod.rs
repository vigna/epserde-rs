/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Safe serialization and deserialization.
//!
//! The methods of [`CheckedSerialize`] and [`CheckedDeserialize`] are safe
//! counterparts of the methods of [`Serialize`] and [`Deserialize`]: arbitrary
//! input bytes cannot cause undefined behavior, but at most an error or a
//! value different from the one that was serialized. They are available for
//! types implementing the marker trait [`Checked`], which certifies that
//!
//! - every zero-copy type involved accepts every bit pattern and has no
//!   padding (see [`CheckedZeroCopy`]), so ε-copy deserialization can safely
//!   reference the input bytes and serialization writes only initialized
//!   bytes;
//!
//! - values whose type has a validity invariant, such as [`bool`], [`char`],
//!   or the nonzero integer types, are deserialized by value and checked in
//!   constant time;
//!
//! - strings are checked to be valid UTF-8, in time linear in their length.
//!
//! In particular, vectors, boxed slices, and arrays of [`bool`] or [`char`]
//! are not [`Checked`], as they are ε-copy deserialized as references to the
//! input bytes, which would require a linear-time check.
//!
//! The header of the serialized data is checked as usual, so type mismatches
//! are detected as errors; however, the soundness of checked deserialization
//! does not depend on the header, but only on the guarantees above.
//!
//! Memory mapping a file ([`CheckedDeserialize::mmap_checked`]) is still
//! unsafe, as the file might be modified while it is mapped; its only safety
//! requirement is that this does not happen. The other methods loading from
//! a file copy it into private memory, and are safe.
//!
//! Types that do not satisfy the requirements above can be (de)serialized
//! using the unsafe methods of [`Serialize`] and [`Deserialize`], which
//! perform no validation. The two families of methods use the same format, so
//! data serialized by either can be deserialized by the other.
//!
//! # Deriving
//!
//! The [`Epserde`] derive macro implements [`Checked`] when the type is
//! marked with `#[epserde(checked)]`, provided that the types of all its
//! fields implement [`Checked`]. For zero-copy types, it additionally
//! implements [`CheckedZeroCopy`], and requires the type to implement the
//! [`FromBytes`] and [`IntoBytes`] traits of the [`zerocopy`] crate, which
//! verify the absence of invalid bit patterns and of padding. The [`zerocopy`]
//! crate is re-exported by this module, so that its derive macros can be used
//! with `#[zerocopy(crate = "epserde::checked::zerocopy")]` without depending
//! on it directly.
//!
//! # Examples
//!
//! ```rust
//! # #[cfg(all(feature = "derive", feature = "std"))]
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use epserde::checked::zerocopy::{FromBytes, IntoBytes};
//! use epserde::prelude::*;
//!
//! #[derive(Epserde, FromBytes, IntoBytes, Debug, PartialEq, Clone, Copy)]
//! #[zerocopy(crate = "epserde::checked::zerocopy")]
//! #[repr(C)]
//! #[epserde(zero_copy, checked)]
//! struct Point {
//!     x: u32,
//!     y: u32,
//! }
//!
//! #[derive(Epserde, Debug, PartialEq)]
//! #[epserde(checked)]
//! struct Shape<P> {
//!     points: P,
//!     name: String,
//!     closed: bool,
//! }
//!
//! let shape = Shape {
//!     points: vec![Point { x: 0, y: 0 }, Point { x: 1, y: 2 }],
//!     name: "segment".to_string(),
//!     closed: false,
//! };
//!
//! let mut cursor = <AlignedCursor>::new();
//! shape.serialize_checked(&mut cursor)?;
//!
//! // No unsafe code: points is ε-copy deserialized as a &[Point]
//! let eps = <Shape<Vec<Point>>>::deserialize_eps_checked(cursor.as_bytes())?;
//! assert_eq!(eps.points, shape.points.as_slice());
//! assert_eq!(eps.name, "segment");
//!
//! // Corrupting the bool field yields an error
//! let mut bytes = cursor.as_bytes().to_vec();
//! *bytes.last_mut().unwrap() = 2;
//! let mut reader = std::io::Cursor::new(&bytes);
//! assert!(<Shape<Vec<Point>>>::deserialize_full_checked(&mut reader).is_err());
//! # Ok(())
//! # }
//! # #[cfg(not(all(feature = "derive", feature = "std")))]
//! # fn main() {}
//! ```
//!
//! [`Serialize`]: crate::ser::Serialize
//! [`Deserialize`]: crate::deser::Deserialize
//! [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
//! [`FromBytes`]: zerocopy::FromBytes
//! [`IntoBytes`]: zerocopy::IntoBytes

mod impls;

pub use zerocopy;

#[cfg(feature = "mmap")]
use crate::deser::Flags;
use crate::deser::{
    self, DeserInner, DeserType, MemCase, ReadNoStd, ReaderWithPos, SliceWithPos, check_header,
    read_mem_with,
};
use crate::ser::{self, SerInner, Serialize, WriteNoStd};
use crate::traits::{AlignHash, CopySelector, Deep, TypeHash, Zero};

#[cfg(feature = "std")]
use std::{io::BufReader, path::Path};

/// Marker trait for types supporting safe serialization and deserialization
/// through [`CheckedSerialize`] and [`CheckedDeserialize`].
///
/// See the [module documentation] for the guarantees this trait provides.
/// You should not implement this trait manually, but rather use
/// `#[epserde(checked)]` with the [`Epserde`] derive macro.
///
/// # Safety
///
/// Implementing this trait certifies that:
///
/// - serializing a value of the type writes only initialized bytes (in
///   particular, the zero-copy values it contains have no padding);
///
/// - deserializing the type (full-copy or ε-copy) from a backend in checked
///   mode (see [`ReadWithPos::is_checked`]) is sound for every input, that
///   is, it either returns a valid value or an error.
///
/// [module documentation]: crate::checked
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`ReadWithPos::is_checked`]: crate::deser::ReadWithPos::is_checked
pub unsafe trait Checked {}

/// Marker trait for zero-copy types supporting safe serialization and
/// deserialization.
///
/// You should not implement this trait manually, but rather use
/// `#[epserde(zero_copy, checked)]` with the [`Epserde`] derive macro, which
/// requires the type to implement [`FromBytes`] and [`IntoBytes`].
///
/// # Safety
///
/// The type must be zero-copy, every bit pattern of [`size_of::<Self>()`]
/// bytes must be a valid value of the type, and the type must have no
/// padding bytes.
///
/// [`size_of::<Self>()`]: core::mem::size_of
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [`FromBytes`]: zerocopy::FromBytes
/// [`IntoBytes`]: zerocopy::IntoBytes
pub unsafe trait CheckedZeroCopy {}

/// Selects the requirement for the elements of a sequence (vector, boxed
/// slice, slice, or array) to be [`Checked`] depending on their
/// [`CopySelector`].
///
/// Zero-copy elements are ε-copy deserialized as references to the input
/// bytes, so they must implement [`CheckedZeroCopy`]; deep-copy elements must
/// implement [`Checked`]. Thus, for example, `Vec<bool>` is not [`Checked`],
/// whereas `Vec<Option<bool>>` is.
///
/// # Safety
///
/// The implementations for [`Zero`] must satisfy the requirements of
/// [`CheckedZeroCopy`]; those for [`Deep`] must satisfy the requirements of
/// [`Checked`].
pub unsafe trait CheckedElem<C: CopySelector> {}

unsafe impl<T: CheckedZeroCopy> CheckedElem<Zero> for T {}

unsafe impl<T: Checked> CheckedElem<Deep> for T {}

/// Safe serialization of [`Checked`] types.
///
/// The methods of this trait are safe counterparts of those of
/// [`Serialize`]: since [`Checked`] types contain no padding, serialization
/// writes only initialized bytes. See the [module documentation]. Types that
/// do not implement [`Checked`] can be serialized using the unsafe methods of
/// [`Serialize`].
///
/// [module documentation]: crate::checked
pub trait CheckedSerialize: Serialize {
    /// Serializes the type using the given backend, returning the number of
    /// bytes written.
    ///
    /// See [`Serialize::serialize`].
    fn serialize_checked(&self, backend: &mut impl WriteNoStd) -> ser::Result<usize>;

    /// Convenience method to serialize to a file.
    ///
    /// See [`Serialize::store`].
    #[cfg(feature = "std")]
    fn store_checked(&self, path: impl AsRef<Path>) -> ser::Result<()>;
}

impl<T: SerInner<SerType: TypeHash + AlignHash> + Checked> CheckedSerialize for T {
    fn serialize_checked(&self, backend: &mut impl WriteNoStd) -> ser::Result<usize> {
        // SAFETY: Checked types write only initialized bytes
        unsafe { self.serialize(backend) }
    }

    #[cfg(feature = "std")]
    fn store_checked(&self, path: impl AsRef<Path>) -> ser::Result<()> {
        // SAFETY: Checked types write only initialized bytes
        unsafe { self.store(path) }
    }
}

/// Safe deserialization of [`Checked`] types.
///
/// The methods of this trait are safe counterparts of those of
/// [`Deserialize`]: arbitrary input bytes cause at most an error or a value
/// different from the one that was serialized. See the [module
/// documentation]. Types that do not implement [`Checked`] can be
/// deserialized using the unsafe methods of [`Deserialize`], which perform no
/// validation.
///
/// [`Deserialize`]: crate::deser::Deserialize
/// [module documentation]: crate::checked
pub trait CheckedDeserialize: crate::deser::Deserialize {
    /// Fully deserializes a structure of this type from the given backend.
    ///
    /// See [`Deserialize::deserialize_full`].
    ///
    /// [`Deserialize::deserialize_full`]: crate::deser::Deserialize::deserialize_full
    fn deserialize_full_checked(backend: &mut impl ReadNoStd) -> deser::Result<Self>;

    /// ε-copy deserializes a structure of this type from the given backend.
    ///
    /// The backend must be suitably aligned: see the [alignment section] of
    /// the documentation of [`Deserialize`]. Insufficient alignment is
    /// reported as an error.
    ///
    /// See [`Deserialize::deserialize_eps`].
    ///
    /// [alignment section]: crate::deser::Deserialize#alignment
    /// [`Deserialize`]: crate::deser::Deserialize
    /// [`Deserialize::deserialize_eps`]: crate::deser::Deserialize::deserialize_eps
    fn deserialize_eps_checked(backend: &'_ [u8]) -> deser::Result<DeserType<'_, Self>>;

    /// Convenience method to fully deserialize from a file.
    ///
    /// See [`Deserialize::load_full`].
    ///
    /// [`Deserialize::load_full`]: crate::deser::Deserialize::load_full
    #[cfg(feature = "std")]
    fn load_full_checked(path: impl AsRef<Path>) -> anyhow::Result<Self>;

    /// Reads data from a reader into heap-allocated memory and ε-copy
    /// deserializes a data structure from it, returning a [`MemCase`]
    /// containing the data structure and the memory.
    ///
    /// See [`Deserialize::read_mem`].
    ///
    /// [`Deserialize::read_mem`]: crate::deser::Deserialize::read_mem
    fn read_mem_checked(read: impl ReadNoStd, size: usize) -> anyhow::Result<MemCase<Self>>;

    /// Loads a file into heap-allocated memory and ε-copy deserializes a data
    /// structure from it, returning a [`MemCase`] containing the data
    /// structure and the memory.
    ///
    /// See [`Deserialize::load_mem`].
    ///
    /// [`Deserialize::load_mem`]: crate::deser::Deserialize::load_mem
    #[cfg(feature = "std")]
    fn load_mem_checked(path: impl AsRef<Path>) -> anyhow::Result<MemCase<Self>>;

    /// Reads data from a reader into `mmap()`-allocated memory and ε-copy
    /// deserializes a data structure from it, returning a [`MemCase`]
    /// containing the data structure and the memory.
    ///
    /// See [`Deserialize::read_mmap`].
    ///
    /// [`Deserialize::read_mmap`]: crate::deser::Deserialize::read_mmap
    #[cfg(feature = "mmap")]
    fn read_mmap_checked(
        read: impl ReadNoStd,
        size: usize,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>>;

    /// Loads a file into `mmap()`-allocated memory and ε-copy deserializes a
    /// data structure from it, returning a [`MemCase`] containing the data
    /// structure and the memory.
    ///
    /// See [`Deserialize::load_mmap`].
    ///
    /// [`Deserialize::load_mmap`]: crate::deser::Deserialize::load_mmap
    #[cfg(all(feature = "mmap", feature = "std"))]
    fn load_mmap_checked(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>>;

    /// Memory maps a file and ε-copy deserializes a data structure from it,
    /// returning a [`MemCase`] containing the data structure and the memory
    /// mapping.
    ///
    /// See [`Deserialize::mmap`].
    ///
    /// # Safety
    ///
    /// This is the only requirement: the content of the file is checked as
    /// in [`deserialize_eps_checked`], but the file must not be modified or
    /// truncated (by this or any other process) for as long as the returned
    /// [`MemCase`] exists, as the deserialized structure references the
    /// mapped memory (see [mmap's `with_file`'s documentation]). If this
    /// cannot be guaranteed, use [`load_mmap_checked`] or
    /// [`load_mem_checked`], which copy the file into private memory.
    ///
    /// [`deserialize_eps_checked`]: Self::deserialize_eps_checked
    /// [`load_mmap_checked`]: Self::load_mmap_checked
    /// [`load_mem_checked`]: Self::load_mem_checked
    ///
    /// [`Deserialize::mmap`]: crate::deser::Deserialize::mmap
    /// [mmap's `with_file`'s documentation]: https://docs.rs/mmap-rs/latest/mmap_rs/struct.MmapOptions.html#method.with_file
    #[cfg(all(feature = "mmap", feature = "std"))]
    unsafe fn mmap_checked(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>>;
}

impl<T: SerInner<SerType: TypeHash + AlignHash> + DeserInner + Checked> CheckedDeserialize for T {
    fn deserialize_full_checked(backend: &mut impl ReadNoStd) -> deser::Result<Self> {
        let mut backend = ReaderWithPos::new_checked(backend);
        check_header::<Self>(&mut backend)?;
        // SAFETY: Self is Checked and the backend is in checked mode
        unsafe { Self::_deser_full_inner(&mut backend) }
    }

    fn deserialize_eps_checked(backend: &'_ [u8]) -> deser::Result<DeserType<'_, Self>> {
        let mut backend = SliceWithPos::new_checked(backend);
        check_header::<Self>(&mut backend)?;
        // SAFETY: Self is Checked and the backend is in checked mode
        unsafe { Self::_deser_eps_inner(&mut backend) }
    }

    #[cfg(feature = "std")]
    fn load_full_checked(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let file = std::fs::File::open(path).map_err(deser::Error::FileOpenError)?;
        let mut buf_reader = BufReader::new(file);
        Self::deserialize_full_checked(&mut buf_reader).map_err(|e| e.into())
    }

    fn read_mem_checked(read: impl ReadNoStd, size: usize) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the memory is zeroed before being passed to the reader, and
        // checked deserialization is sound on every input
        unsafe { read_mem_with(read, size, true, |mem| Self::deserialize_eps_checked(mem)) }
    }

    #[cfg(feature = "std")]
    fn load_mem_checked(path: impl AsRef<Path>) -> anyhow::Result<MemCase<Self>> {
        let (file, file_len) = open_with_len(path)?;
        Self::read_mem_checked(file, file_len)
    }

    #[cfg(feature = "mmap")]
    fn read_mmap_checked(
        read: impl ReadNoStd,
        size: usize,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: anonymous memory mappings are zero-initialized, and checked
        // deserialization is sound on every input
        unsafe {
            crate::deser::read_mmap_with(read, size, flags, |mem| {
                Self::deserialize_eps_checked(mem)
            })
        }
    }

    #[cfg(all(feature = "mmap", feature = "std"))]
    fn load_mmap_checked(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>> {
        let (file, file_len) = open_with_len(path)?;
        Self::read_mmap_checked(file, file_len, flags)
    }

    #[cfg(all(feature = "mmap", feature = "std"))]
    unsafe fn mmap_checked(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: checked deserialization is sound on every input, and the
        // caller guarantees that the file is not modified or truncated while
        // mapped
        unsafe { crate::deser::mmap_with(path, flags, |mem| Self::deserialize_eps_checked(mem)) }
    }
}

/// Opens a file, returning it with its length, and checking that the length
/// fits the current architecture.
#[cfg(feature = "std")]
fn open_with_len(path: impl AsRef<Path>) -> anyhow::Result<(std::fs::File, usize)> {
    let file_len = path
        .as_ref()
        .metadata()
        .map_err(deser::Error::FileOpenError)?
        .len();
    anyhow::ensure!(
        file_len <= isize::MAX as u64,
        "File too large for the current architecture (longer than isize::MAX)"
    );
    let file = std::fs::File::open(path).map_err(deser::Error::FileOpenError)?;
    Ok((file, file_len as usize))
}
