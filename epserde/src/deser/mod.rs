/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Deserialization traits and types.
//!
//! [`Deserialize`] is the main deserialization trait. The method
//! [`deserialize_eps_checked`] implements ε-copy deserialization, whereas
//! [`deserialize_full_checked`] implements full-copy deserialization; both have
//! an [unchecked version]. The implementation of this trait is based on
//! [`DeserInner`], which is automatically derived with `#[derive(Epserde)]`.
//!
//! [`deserialize_eps_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_eps_checked
//! [`deserialize_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_full_checked
//! [unchecked version]: Deserialize#unchecked-deserialization

use crate::ser::SerInner;
use crate::traits::*;
use crate::{MAGIC, MAGIC_REV, VERSION};
use aliasable::boxed::AliasableBox;
use maybe_dangling::MaybeDangling;

pub mod helpers;
pub use helpers::*;
pub mod mem_case;
pub use mem_case::*;
pub mod read;
pub use read::*;
pub mod reader_with_pos;
pub use reader_with_pos::*;
pub mod slice_with_pos;
pub use slice_with_pos::*;

#[cfg(not(feature = "std"))]
use alloc::{
    boxed::Box,
    string::{String, ToString},
    vec::Vec,
};
#[cfg(feature = "std")]
use std::{io::BufReader, path::Path};

#[cfg(feature = "checked")]
use crate::checked::Checkable;

/// The result type for deserialization, using the deserialization [`Error`].
pub type Result<T> = core::result::Result<T, Error>;

/// A shorthand for the [deserialization associated type].
///
/// [deserialization associated type]: DeserInner::DeserType
pub type DeserType<'a, T> = <T as DeserInner>::DeserType<'a>;

/// A 256-bit type or alignment hash, rendered as lowercase hexadecimal in
/// deserialization error messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hash256(pub [u8; 32]);

impl core::fmt::Display for Hash256 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
/// Errors that can happen during deserialization.
pub enum Error {
    /// A convenience method (e.g., [`Deserialize::load_full_checked`]) could
    /// not open the provided file or read its metadata.
    ///
    /// [`Deserialize::load_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_full_checked
    #[cfg(feature = "std")]
    #[error("Error opening or inspecting file during ε-serde deserialization: {0}")]
    FileOpenError(#[source] std::io::Error),
    /// The underlying [`std::io::Read`] returned an error.
    #[cfg(feature = "std")]
    #[error("I/O error during ε-serde deserialization: {0}")]
    IoError(#[source] std::io::Error),
    /// There is not enough data (e.g., the serialized data is truncated).
    ///
    /// When the `std` feature is enabled, standard-library readers report
    /// end-of-file conditions through this variant and every other failure
    /// through [`IoError`]. This variant is also returned by a
    /// [`ReaderWithPos`] whose position would overflow `usize`.
    ///
    /// [`IoError`]: https://docs.rs/epserde/latest/epserde/deser/enum.Error.html#variant.IoError
    #[error("Read error during ε-serde deserialization")]
    ReadError,
    /// A length prefix read from the stream requests more capacity than can be
    /// addressed or allocated, either because the resulting size in bytes
    /// overflows `usize` or exceeds the maximum allocation size, or because the
    /// allocator is out of memory. This usually means the serialized data is
    /// truncated or corrupted.
    #[error("Capacity overflow while allocating a collection during ε-serde deserialization")]
    CapacityOverflow,
    /// The file is from ε-serde but the endianness is wrong.
    #[cfg_attr(
        target_endian = "big",
        error("The current arch is big-endian but the data is little-endian.")
    )]
    #[cfg_attr(
        target_endian = "little",
        error("The current arch is little-endian but the data is big-endian.")
    )]
    EndiannessMismatch,
    /// Some fields are not properly aligned.
    ///
    /// See the [alignment section] of the documentation of [`Deserialize`].
    ///
    /// [alignment section]: Deserialize#alignment
    #[error(
        "Alignment error. Most likely you are deserializing from a memory region with insufficient alignment (DeserInner::eps_align_of returns a sufficient alignment)."
    )]
    AlignmentError,
    /// The file was serialized with a version of ε-serde that is not
    /// compatible.
    #[error("Major version mismatch. Expected {major} but got {0}.", major = VERSION.0)]
    MajorVersionMismatch(u16),
    /// The file was serialized with a compatible, but too new version of
    /// ε-serde so we might be missing features.
    #[error("Minor version mismatch. Expected {minor} but got {0}.", minor = VERSION.1)]
    MinorVersionMismatch(u16),
    /// The pointer width of the serialized file is different from the pointer
    /// width of the current architecture. For example, the file was serialized
    /// on a 64-bit machine and we are trying to deserialize it on a 32-bit
    /// machine.
    #[error("The file was serialized on an architecture where a usize has size {0}, but on the current architecture it has size {size}.", size = core::mem::size_of::<usize>())]
    UsizeSizeMismatch(usize),
    /// The magic cookie is wrong. The byte sequence does not come from ε-serde.
    #[error("Wrong magic cookie 0x{0:016x}. The byte stream does not come from ε-serde.")]
    InvalidMagicCookie(u64),
    /// A tag of a deep-copy enum is wrong (e.g., for [`Option`]). The tags of
    /// zero-copy enums are validated with the rest of their bits, and yield
    /// [`InvalidValue`].
    ///
    /// [`InvalidValue`]: Error::InvalidValue
    #[error("Invalid tag: 0x{0:02x}")]
    InvalidTag(usize),
    /// The bit pattern of a value is invalid for its type (e.g., a [`bool`]
    /// byte different from `0` and `1`, or an invalid tag of a zero-copy enum).
    /// Only checked deserialization detects this error.
    #[error("Invalid value for type {0}")]
    InvalidValue(&'static str),
    /// A string is not valid UTF-8. Only checked deserialization detects this
    /// error.
    #[error("Invalid UTF-8 string: {0}")]
    InvalidUtf8(#[source] core::str::Utf8Error),
    /// The type does not support full-copy deserialization (e.g., because it
    /// contains references, so there is no owned value to return).
    #[error("The type {0} does not support full-copy deserialization")]
    FullCopyUnsupported(&'static str),
    /// The type hash is wrong. Probably the user is trying to deserialize a
    /// file with the wrong type.
    #[error(
        r#"Wrong type hash
Actual: 0x{ser_type_hash}; expected: 0x{self_type_hash}.

The serialized type is
    {ser_type_name},
but the deserializing type on which the deserialization method was invoked is
    {self_type_name},
which has serialization type
    {self_ser_type_name}.

You are trying to deserialize a file with the wrong type."#
    )]
    TypeHashMismatch {
        /// The name of the type that was serialized.
        ser_type_name: String,
        /// The [`TypeHash`] of the type that was serialized.
        ser_type_hash: Box<Hash256>,
        /// The name of the type on which the deserialization method was called.
        self_type_name: String,
        /// The name of the serialization type of `self_type_name`.
        self_ser_type_name: String,
        /// The [`TypeHash`] of the type on which the deserialization method was
        /// called.
        self_type_hash: Box<Hash256>,
    },
    /// The alignment hash is wrong. Probably the user is trying to deserialize
    /// a file with some zero-copy type that has different in-memory
    /// representations on the serialization architecture and on the current
    /// one, usually because of alignment issues.
    #[error(
        r#"Wrong alignment hash
Actual: 0x{ser_align_hash}; expected: 0x{self_align_hash}.

The serialized type is
    {ser_type_name},
but the deserializing type on which the deserialization method was invoked is
    {self_type_name},
which has serialization type
    {self_ser_type_name}.

You are trying to deserialize a file that was serialized on an
architecture with incompatible alignment requirements."#
    )]
    AlignHashMismatch {
        /// The name of the type that was serialized.
        ser_type_name: String,
        /// The [`AlignHash`] of the type that was serialized.
        ser_align_hash: Box<Hash256>,
        /// The name of the type on which the deserialization method was called.
        self_type_name: String,
        /// The name of the serialization type of `self_type_name`.
        self_ser_type_name: String,
        /// The [`AlignHash`] of the type on which the deserialization method
        /// was called.
        self_align_hash: Box<Hash256>,
    },
}

/// A zero-sized type covariant in `T`, used by
/// [`DeserInner::__check_covariance`] to prove that a deserialization type is
/// covariant in its lifetime parameter.
///
/// Instances cannot be created outside this crate, so a safe implementation of
/// [`DeserInner::__check_covariance`] can return only its argument, which is
/// possible only if the deserialization type is covariant. Usually, the method
/// is implemented with the macro [`check_covariance!`], so there is no need to
/// mention this type.
///
/// [`check_covariance!`]: crate::check_covariance
pub struct CovariantProof<T>(core::marker::PhantomData<fn() -> T>);

impl<T> CovariantProof<T> {
    pub(crate) const fn new() -> Self {
        CovariantProof(core::marker::PhantomData)
    }
}

/// Calls [`DeserInner::__check_covariance`] on `T`, detecting non-returning
/// implementations at runtime.
///
/// This function can be used in custom implementations to verify field-level
/// covariance without accessing [`CovariantProof`]'s constructor. In
/// particular, it is used by the derive macro.
#[inline(always)]
pub fn __check_type_covariance<T: DeserInner>() {
    let _ = T::__check_covariance(CovariantProof::<T::DeserType<'static>>::new());
}

/// Implements [`DeserInner::__check_covariance`] for types whose [`DeserType`]
/// is directly covariant in its lifetime parameter (i.e., `{ proof }`
/// compiles).
///
/// Use this when [`DeserType<'a>`] does not involve any associated-type
/// projection, so the compiler can verify covariance directly. Typical cases
/// include types where `DeserType<'a>` is `Self`, `&'a Self`, or any other
/// concrete covariant type.
///
/// [`DeserType<'a>`]: DeserInner::DeserType
#[macro_export]
macro_rules! check_covariance {
    () => {
        #[inline(always)]
        fn __check_covariance<'__long: '__short, '__short>(
            proof: $crate::deser::CovariantProof<Self::DeserType<'__long>>,
        ) -> $crate::deser::CovariantProof<Self::DeserType<'__short>> {
            proof
        }
    };
}

/// Implements [`DeserInner::__check_covariance`] with an `unsafe` transmute for
/// types in which the compiler cannot see through associated-type projections.
///
/// The macro accepts a list of types whose covariance is verified by calling
/// [`__check_type_covariance`] on each, mirroring what the derive macro does
/// for structs and enums.
///
/// # Safety
///
/// The caller must ensure that the type itself is covariant in its type
/// parameters. The macro verifies that the [`DeserType`] of each listed type is
/// covariant (via its own [`__check_covariance`]), but the type's own
/// covariance (e.g., `Vec`, `Box` being covariant) must be known from its
/// definition.
///
/// [`DeserType`]: DeserInner::DeserType
/// [`__check_covariance`]: crate::deser::DeserInner::__check_covariance
#[macro_export]
macro_rules! unsafe_assume_covariance {
    ($($type:ty),* $(,)?) => {
        #[allow(clippy::useless_transmute)]
        #[inline(always)]
        fn __check_covariance<'__long: '__short, '__short>(
            proof: $crate::deser::CovariantProof<Self::DeserType<'__long>>,
        ) -> $crate::deser::CovariantProof<Self::DeserType<'__short>> {
            $(
                $crate::deser::__check_type_covariance::<$type>();
            )*
            // SAFETY: see the safety documentation of this macro.
            unsafe { ::core::mem::transmute(proof) }
        }
    };
}

/// Deserializes a data structure from the bytes of a backend using `deser`,
/// returning a [`MemCase`] containing the data structure and the backend.
///
/// The serialized data is given by the bytes of the backend in the given range.
/// The bytes outside of the range are not part of the data (e.g., they follow
/// it in the allocated memory), so they are not passed to `deser`.
///
/// # Safety
///
/// `deser` must be sound on the bytes of `backend`, which must not be
/// [`MemBackend::None`].
unsafe fn deser_from_backend<S: DeserInner>(
    backend: MemBackend,
    range: core::ops::Range<usize>,
    deser: impl FnOnce(&'static [u8]) -> Result<DeserType<'static, S>>,
) -> anyhow::Result<MemCase<S>> {
    let mem = backend.as_bytes().unwrap();
    // SAFETY: the bytes are owned by the backend, and they do not move with it;
    // they are freed only when the backend is dropped, that is, at the end of
    // this function if there is an error or a panic, or, in a MemCase, after
    // the data structure, which is the first field
    let mem: &'static [u8] = unsafe { core::mem::transmute::<&[u8], &'static [u8]>(mem) };
    let s = deser(&mem[range])?;
    Ok(MemCase(MaybeDangling::new(s), backend))
}

/// The number of bytes that [`read_mem_with`] zeroes, and then reads, at a
/// time.
const ZEROED_CHUNK_LEN: usize = 1 << 20;

/// Reads data from a reader into heap-allocated memory and deserializes a
/// data structure from it using `deser`, returning a [`MemCase`] containing
/// the data structure and the memory.
///
/// If `zeroed` is true, the memory is zeroed before being passed to
/// [`ReadNoStd::read_exact`], which is called on chunks of
/// [`ZEROED_CHUNK_LEN`] bytes.
///
/// The data is stored at an address that is a multiple of
/// [`DeserInner::eps_align_of`].
///
/// See [`Deserialize::read_mem_unchecked`].
///
/// # Safety
///
/// `deser` must be sound on the bytes read from `read`.
pub(crate) unsafe fn read_mem_with<S: DeserInner>(
    mut read: impl ReadNoStd,
    size: usize,
    zeroed: bool,
    deser: impl FnOnce(&'static [u8]) -> Result<DeserType<'static, S>>,
) -> anyhow::Result<MemCase<S>> {
    let block_len = align_of::<MemoryAlignment>();
    // The backend is made of blocks, so it is aligned to the length of a
    // block: if the type needs a larger alignment, we allocate enough memory to
    // be able to store the data at a suitable offset.
    let align = S::eps_align_of().max(block_len);
    // Round up to a multiple of the length of a block; the maximum with
    // block_len guarantees a nonzero allocation size even when size is zero.
    let capacity = size
        .checked_add(align - block_len)
        .and_then(|len| len.checked_add(crate::pad_align_to(len, block_len)))
        .ok_or_else(|| anyhow::anyhow!("Size too large: adding alignment padding overflows usize"))?
        .max(block_len);
    // The data is read directly into the spare capacity of the vector
    let mut aligned_vec = <Vec<MemoryAlignment>>::new();
    aligned_vec
        .try_reserve_exact(capacity / block_len)
        .map_err(|_| Error::CapacityOverflow)?;
    let start = aligned_vec.as_mut_ptr() as *mut u8;
    // At most align - block_len, as start is a multiple of block_len
    let offset = crate::pad_align_to(start as usize, align);
    // SAFETY: offset + size is at most capacity
    let bytes = unsafe {
        start.write_bytes(0, offset);
        start.add(offset)
    };
    // The memory is zeroed just before it is read into, and not all at once,
    // so that it is not resident before it is needed (see open_content)
    let chunk_len = if zeroed {
        ZEROED_CHUNK_LEN
    } else {
        size.max(1)
    };
    let mut pos = 0;
    while pos < size {
        let len = chunk_len.min(size - pos);
        // SAFETY: the chunk is within the size bytes starting at bytes
        let chunk = unsafe {
            if zeroed {
                bytes.add(pos).write_bytes(0, len);
            }
            core::slice::from_raw_parts_mut(bytes.add(pos), len)
        };
        read.read_exact(chunk)?;
        pos += len;
    }
    // Fixes the last few bytes to guarantee zero-extension semantics
    // for bit vectors and full-vector initialization.
    //
    // SAFETY: the allocation contains capacity - offset bytes starting at
    // bytes. All its bytes are initialized when the length is set: the first
    // offset bytes have been zeroed above, the next size bytes have been filled
    // by read_exact (which errors out on short reads), and the remaining ones
    // are zeroed here.
    unsafe {
        bytes.add(size).write_bytes(0, capacity - offset - size);
        aligned_vec.set_len(capacity / block_len);
    }

    let backend = MemBackend::Memory(AliasableBox::from(aligned_vec.into_boxed_slice()));

    // SAFETY: the caller guarantees that deser is sound on the bytes read
    unsafe { deser_from_backend(backend, offset..offset + size, deser) }
}

/// Reads data from a reader into `mmap()`-allocated memory and deserializes
/// a data structure from it using `deser`, returning a [`MemCase`] containing
/// the data structure and the memory.
///
/// See [`Deserialize::read_mmap_unchecked`].
///
/// # Safety
///
/// `deser` must be sound on the bytes read from `read`.
#[cfg(feature = "mmap")]
pub(crate) unsafe fn read_mmap_with<S: DeserInner>(
    mut read: impl ReadNoStd,
    size: usize,
    flags: Flags,
    deser: impl FnOnce(&'static [u8]) -> Result<DeserType<'static, S>>,
) -> anyhow::Result<MemCase<S>> {
    // The memory is aligned to the size of a page: if the type needs a larger
    // alignment, we allocate enough memory to be able to store the data at a
    // suitable offset.
    let align = S::eps_align_of();
    // The maximum with 16 guarantees a nonzero mapping size even when
    // size is zero.
    let capacity = size
        .checked_add(align.saturating_sub(mmap_rs::MmapOptions::page_size()))
        .and_then(|len| len.checked_add(crate::pad_align_to(len, 16)))
        .ok_or_else(|| anyhow::anyhow!("Size too large: adding alignment padding overflows usize"))?
        .max(16);

    let mut mmap = mmap_rs::MmapOptions::new(capacity)?
        .with_flags(flags.mmap_flags())
        .map_mut()?;
    let offset = crate::pad_align_to(mmap.as_ptr() as usize, align);
    let range = offset..offset + size;
    read.read_exact(&mut mmap[range.clone()])?;
    // Fixes the last few bytes to guarantee zero-extension semantics
    // for bit vectors.
    mmap[range.end..].fill(0);

    let backend = MemBackend::Mmap(mmap.make_read_only().map_err(|(_, err)| err)?);

    // SAFETY: the caller guarantees that deser is sound on the bytes read
    unsafe { deser_from_backend(backend, range, deser) }
}

/// Memory maps a file and deserializes a data structure from it using
/// `deser`, returning a [`MemCase`] containing the data structure and the
/// memory mapping.
///
/// See [`Deserialize::mmap_unchecked`].
///
/// # Safety
///
/// `deser` must be sound on the content of the file, and the file must not
/// be modified while it is mapped.
#[cfg(all(feature = "mmap", feature = "std"))]
pub(crate) unsafe fn mmap_with<S: DeserInner>(
    path: impl AsRef<Path>,
    flags: Flags,
    deser: impl FnOnce(&'static [u8]) -> Result<DeserType<'static, S>>,
) -> anyhow::Result<MemCase<S>> {
    let (file, file_len) = open_with_len(path)?;

    let mmap = unsafe {
        mmap_rs::MmapOptions::new(file_len)?
            .with_flags(flags.mmap_flags())
            .with_file(&file, 0)
            .map()?
    };

    // SAFETY: the caller guarantees that deser is sound on the content of the
    // file, and that the file is not modified
    unsafe { deser_from_backend(MemBackend::Mmap(mmap), 0..file_len, deser) }
}

/// Main deserialization trait. It is separated from [`DeserInner`] to prevent
/// users from modifying its behavior, and to hide internal deserialization
/// methods.
///
/// The main methods are [`deserialize_full_checked`], which full-copy
/// deserializes from a reader, and [`deserialize_eps_checked`], which ε-copy
/// deserializes from a byte slice. There are also convenience methods that
/// load, or map into memory, data that has been previously serialized; those
/// performing ε-copy deserialization return a [`MemCase`], which contains both
/// the deserialized instance and the memory it references:
///
/// | Method                       | Deserialization | Source     | Memory              |
/// | ---------------------------- | --------------- | ---------- | ------------------- |
/// | [`deserialize_full_checked`] | full-copy       | reader     |                     |
/// | [`load_full_checked`]        | full-copy       | file       |                     |
/// | [`deserialize_eps_checked`]  | ε-copy          | byte slice | the slice           |
/// | [`read_mem_checked`]         | ε-copy          | reader     | heap                |
/// | [`load_mem_checked`]         | ε-copy          | file       | heap                |
/// | [`read_mmap_checked`]        | ε-copy          | reader     | `mmap()`-allocated  |
/// | [`load_mmap_checked`]        | ε-copy          | file       | `mmap()`-allocated  |
/// | [`mmap_checked`]             | ε-copy          | file       | memory-mapped file  |
///
/// ε-serde supports many [standard types]; you can make your own types
/// deserializable with the [`Epserde`] derive macro, which can be controlled by
/// a number of [attributes](#attributes).
///
/// # Checked deserialization
///
/// The methods above are _checked_: they validate the deserialized values, so
/// they are safe whatever the input (except for [`mmap_checked`], as the file
/// might be modified while it is mapped). They are available with the feature
/// `checked`, which is enabled by default, for types implementing
/// [`Checkable`]: all standard types, and all types deriving [`Epserde`] whose
/// fields have types implementing [`Checkable`].
///
/// Validation takes [linear time] on strings, and on sequences of zero-copy
/// values whose type has invalid bit patterns (e.g., `bool`). Moreover, [memory
/// usage] is proportional to the length of the input, also when the input
/// contains corrupted lengths (apart from a few pathological cases).
///
/// The checked methods also evaluate at compile time the [assertions] made by
/// the [attributes](#attributes) of the types involved, so using them on an
/// instantiation of a generic type violating its attributes is a compile-time
/// error. See the [`checked`] module for more details.
///
/// # Unchecked deserialization
///
/// Each checked method has an _unchecked_ version, whose name ends with
/// `_unchecked` (e.g., [`deserialize_eps_unchecked`]), which performs no
/// validation. The unchecked methods can be faster, and they are available for
/// all types, but they are unsafe: they must be used only on data coming from a
/// correct serialization (see [below](#safety)). On such data, a checked method
/// and its unchecked version return the same value.
///
/// The methods without a suffix (e.g., `deserialize_eps`) are deprecated
/// aliases of the unchecked methods.
///
/// # Attributes
///
/// The following attributes of the [`Epserde`] derive macro are related to
/// deserialization (see the [complete list]):
///
/// - `#[epserde(zero_copy)]` declares that a type is [zero-copy], so its
///   instances, and slices of them, are ε-copy deserialized as references;
///   `#[epserde(deep_copy)]` declares that a type is deserialized field by
///   field, even if it could be zero-copy;
///
/// - `#[epserde(force_full_copy)]`, applied to a field, forces its [full-copy
///   deserialization]; `#[epserde(full_copy(T, ...))]` and
///   `#[epserde(phantom(T, ...))]` declare that the listed type parameters are
///   [full-copy] or [phantom];
///
/// - `#[epserde(no_bit_scan)]` and `#[epserde(no_utf8_scan)]`
///   [assert][assertions] that checked deserialization does not validate in
///   linear time sequences of zero-copy values, or strings, respectively;
///
/// - `#[epserde(checkable)]` [asserts][assertions] that a type can be used with
///   the checked methods;
///
/// - `#[epserde(bound(deser = "..."))]` adds [trait bounds] to the
///   implementation.
///
/// # Alignment
///
/// Full-copy deserialization from a reader has no alignment requirement. An
/// ε-copy deserialized structure, instead, contains references to the
/// serialized data, which must thus be sufficiently aligned:
///
/// - if you pass a byte slice to [`deserialize_eps_checked`], it is your
///   responsibility to make sure that the address of the slice is a multiple of
///   the value returned by [`DeserInner::eps_align_of`] on the type; the
///   documentation of the method explains how to obtain such a slice;
///
/// - the methods reading data into memory ([`read_mem_checked`],
///   [`load_mem_checked`], [`read_mmap_checked`], and [`load_mmap_checked`])
///   store the data with that alignment;
///
/// - [`mmap_checked`] provides an alignment to the size of a page, which is
///   sufficient unless the data contains a zero-copy type with a larger
///   alignment;
///
/// - an [`AlignedCursor`] is aligned to its block type (16 bytes by default).
///
/// Insufficient alignment is detected and reported as
/// [`Error::AlignmentError`].
///
/// If you serialize several structures one after the other, the requirement
/// applies to the address of the first byte of each structure, so you must add
/// padding between them: see the [example] in the crate documentation.
///
/// # Safety
///
/// The unchecked methods are unsafe for the following reasons, the first two of
/// which do not concern the checked methods:
///
/// - No validation is performed on deserialized values, whether the
///   deserialization is full-copy or ε-copy. Types with invalid bit patterns
///   are reinterpreted or converted without checking them, so an altered
///   serialized form can produce an invalid value, which is undefined behavior.
///   For example, this can yield an invalid `bool` (not `0`/`1`), an invalid
///   `char` (a surrogate or a value above `0x10FFFF`), a zero [`NonZeroUsize`],
///   or an ill-formed `str`/[`String`]. The data passed to a deserialization
///   method must come from a correct serialization. Structural metadata is
///   still checked: besides the header hashes, tags of types such as [`Option`]
///   are validated and yield [`Error::InvalidTag`] on unknown values.
///
/// - The code assumes that the [`read_exact`] method of the backend does not
///   read the buffer, which might be uninitialized. If the method reads the
///   buffer, it will cause undefined behavior. This is a general issue with
///   Rust as the I/O traits were written before [`MaybeUninit`] was
///   stabilized: the documentation of [`Read::read`] does not allow passing
///   an uninitialized buffer, even if in practice the readers of the
///   standard library do not read it.
///
/// - Memory-mapped files might be modified externally. For this reason,
///   [`mmap_checked`] is unsafe, too, but its only safety requirement is that
///   the file is not modified while it is mapped.
///
/// - Malicious [`TypeHash`]/[`AlignHash`] implementations may lead to reading
///   incompatible structures using the same code. Insufficient alignment is
///   always detected, as explained in the [alignment section](#alignment). A
///   wrong [`PadTo`] implementation similarly desynchronizes the stream with
///   respect to serialization, causing wrong values or errors.
///
/// The last issue is more an issue of security than undefined behavior, but
/// that is in the eye of the beholder.
///
/// [`deserialize_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_full_checked
/// [`deserialize_eps_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_eps_checked
/// [`load_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_full_checked
/// [`read_mem_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.read_mem_checked
/// [`load_mem_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mem_checked
/// [`read_mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.read_mmap_checked
/// [`load_mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mmap_checked
/// [`mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.mmap_checked
/// [`deserialize_eps_unchecked`]: Self::deserialize_eps_unchecked
/// [`Checkable`]: https://docs.rs/epserde/latest/epserde/checked/trait.Checkable.html
/// [`checked`]: https://docs.rs/epserde/latest/epserde/checked/index.html
/// [assertions]: https://docs.rs/epserde/latest/epserde/checked/index.html#assertions
/// [linear time]: https://docs.rs/epserde/latest/epserde/checked/index.html#linear-time-validation
/// [memory usage]: https://docs.rs/epserde/latest/epserde/checked/index.html#memory-usage
/// [`Epserde`]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html
/// [standard types]: crate::impls
/// [complete list]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#attributes
/// [zero-copy]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#zero-copy-and-deep-copy-types
/// [full-copy deserialization]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-force_full_copy-field-attribute
/// [full-copy]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-full_copy-type-level-attribute
/// [phantom]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-phantom-type-level-attribute
/// [trait bounds]: https://docs.rs/epserde/latest/epserde/derive.Epserde.html#the-bound-type-level-attribute
/// [`DeserInner::eps_align_of`]: crate::deser::DeserInner::eps_align_of
/// [`AlignedCursor`]: crate::utils::AlignedCursor
/// [example]: https://docs.rs/epserde/latest/epserde/index.html#several-structures-in-the-same-file
/// [`NonZeroUsize`]: core::num::NonZeroUsize
/// [`read_exact`]: ReadNoStd::read_exact
/// [`MaybeUninit`]: core::mem::MaybeUninit
/// [`Read::read`]: https://doc.rust-lang.org/std/io/trait.Read.html#tymethod.read
pub trait Deserialize: DeserInner {
    /// Fully deserializes a structure of this type from the given reader.
    ///
    /// This method validates the deserialized values, so it is safe on any
    /// input. Validation takes [linear time] on strings, and on sequences of
    /// zero-copy values whose type has invalid bit patterns (e.g., `bool`).
    /// Moreover, as the length of the input is not known, large vectors of
    /// zero-copy values are read in chunks, to bound [memory usage]: to
    /// deserialize the content of a file, [`load_full_checked`] is faster. See
    /// the [`checked`] module for more details.
    ///
    /// If the data comes from a correct serialization, you can avoid the cost
    /// of validation using the [unchecked version] of this method.
    ///
    /// [linear time]: crate::checked#linear-time-validation
    /// [memory usage]: crate::checked#memory-usage
    /// [`load_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_full_checked
    /// [`checked`]: crate::checked
    /// [unchecked version]: Self::deserialize_full_unchecked
    #[cfg(feature = "checked")]
    fn deserialize_full_checked(backend: &mut impl ReadNoStd) -> Result<Self>
    where
        Self: Checkable,
    {
        const { <Self as Checkable>::ASSERTIONS };
        let mut backend = ReaderWithPos::new_checked(backend);
        Self::__check_header(&mut backend)?;
        // SAFETY: Self is Checkable and the backend is in checked mode
        unsafe { Self::_deser_full_inner(&mut backend) }
    }

    /// ε-copy deserializes a structure of this type from the given byte slice.
    ///
    /// This method validates the deserialized values, also when they are
    /// referenced in place, so it is safe on any input. Validation takes
    /// [linear time] on strings, and on sequences of zero-copy values whose
    /// type has invalid bit patterns (e.g., `bool`); the elements of other
    /// sequences of zero-copy values are not inspected. See the [`checked`]
    /// module for more details.
    ///
    /// If the data comes from a correct serialization, you can avoid the cost
    /// of validation using the [unchecked version] of this method.
    ///
    /// # Alignment
    ///
    /// The address of `backend` must be a multiple of the value returned by
    /// [`eps_align_of`] on this type, as otherwise this method might return an
    /// [alignment error], because the returned instance contains references to
    /// `backend`. In general, a vector of bytes is not sufficiently aligned:
    ///
    /// - if the data is in a file or comes from a reader, use one of the
    ///   methods loading data into memory, such as [`load_mem_checked`] and
    ///   [`read_mem_checked`], which allocate memory with a sufficient
    ///   alignment;
    ///
    /// - if you allocate memory yourself, use the value returned by
    ///   [`eps_align_of`] as alignment, or an [`AlignedCursor`] if the
    ///   alignment of its blocks is sufficient;
    ///
    /// - if the data is already in memory, but it is not sufficiently aligned,
    ///   pass it to [`read_mem_checked`], which will copy it.
    ///
    /// See the [alignment section] of the trait documentation for more details.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use epserde::prelude::*;
    /// let data = vec![1_u128, 2, 3];
    /// let mut bytes = Vec::new();
    /// data.serialize_checked(&mut bytes)?;
    ///
    /// // The vector might be sufficiently aligned, but there is no guarantee
    /// if bytes.as_ptr() as usize % <Vec<u128>>::eps_align_of() == 0 {
    ///     let eps = <Vec<u128>>::deserialize_eps_checked(&bytes)?;
    ///     assert_eq!(eps, data);
    /// }
    ///
    /// // This method copies the bytes into memory with a sufficient alignment
    /// let case = <Vec<u128>>::read_mem_checked(bytes.as_slice(), bytes.len())?;
    /// assert_eq!(**case.uncase(), data);
    ///
    /// // The blocks of an AlignedCursor are by default aligned to 16 bytes
    /// assert!(<Vec<u128>>::eps_align_of() <= 16);
    /// let cursor = <AlignedCursor>::from_slice(&bytes);
    /// let eps = <Vec<u128>>::deserialize_eps_checked(cursor.as_bytes())?;
    /// assert_eq!(eps, data);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// [`eps_align_of`]: crate::deser::DeserInner::eps_align_of
    /// [alignment error]: Error::AlignmentError
    /// [`load_mem_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mem_checked
    /// [`read_mem_checked`]: Self::read_mem_checked
    /// [`AlignedCursor`]: crate::utils::AlignedCursor
    /// [alignment section]: Deserialize#alignment
    /// [linear time]: crate::checked#linear-time-validation
    /// [`checked`]: crate::checked
    /// [unchecked version]: Self::deserialize_eps_unchecked
    #[cfg(feature = "checked")]
    fn deserialize_eps_checked(backend: &'_ [u8]) -> Result<Self::DeserType<'_>>
    where
        Self: Checkable,
    {
        const { <Self as Checkable>::ASSERTIONS };
        let mut backend = SliceWithPos::new_checked(backend);
        Self::__check_header(&mut backend)?;
        // SAFETY: Self is Checkable and the backend is in checked mode
        unsafe { Self::_deser_eps_inner(&mut backend) }
    }

    /// Convenience method to fully deserialize from a file.
    ///
    /// The content of the file is validated as in [`deserialize_full_checked`].
    ///
    /// [`deserialize_full_checked`]: Self::deserialize_full_checked
    #[cfg(all(feature = "checked", feature = "std"))]
    fn load_full_checked(path: impl AsRef<Path>) -> anyhow::Result<Self>
    where
        Self: Checkable,
    {
        const { <Self as Checkable>::ASSERTIONS };
        let file = std::fs::File::open(path).map_err(Error::FileOpenError)?;
        // The length of the file is a hint bounding the memory allocated at
        // once (pipes and some special files report a length of zero), so it
        // is never a reason to reject the file, even if it is unavailable or
        // it does not fit the current architecture
        let hint = file
            .metadata()
            .ok()
            .and_then(|metadata| usize::try_from(metadata.len()).ok());
        let mut buf_reader = BufReader::new(file);
        let mut backend = ReaderWithPos::new_checked_with_hint(&mut buf_reader, hint);
        Self::__check_header(&mut backend)?;
        // SAFETY: Self is Checkable and the backend is in checked mode
        Ok(unsafe { Self::_deser_full_inner(&mut backend) }?)
    }

    /// Reads data from a reader into heap-allocated memory and ε-copy
    /// deserializes a data structure from it, returning a [`MemCase`]
    /// containing the data structure and the memory. Excess bytes are zeroed
    /// out.
    ///
    /// The data is stored with a [sufficient alignment] for this type, and it
    /// is validated as in [`deserialize_eps_checked`].
    ///
    /// The data is read in chunks of 1 MiB, each of which is zeroed just before
    /// being read, as safe code cannot pass uninitialized memory to a reader.
    /// If you need the data to be read with a single operation, without zeroing
    /// the memory first, use [`read_mem_unchecked`], which is unsafe and does
    /// not validate the data; [`read_mmap_checked`] is safe, and reads the data
    /// with a single operation into memory zeroed by the operating system.
    ///
    /// For a version using a file path, see [`load_mem_checked`].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use epserde::prelude::*;
    /// let data = vec![1, 2, 3, 4, 5];
    /// let mut buffer = Vec::new();
    /// data.serialize_checked(&mut buffer)?;
    ///
    /// let mem_case = <Vec<i32>>::read_mem_checked(buffer.as_slice(), buffer.len())?;
    /// assert_eq!(**mem_case.uncase(), data);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// [sufficient alignment]: Deserialize#alignment
    /// [`deserialize_eps_checked`]: Self::deserialize_eps_checked
    /// [`load_mem_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mem_checked
    /// [`read_mem_unchecked`]: Self::read_mem_unchecked
    /// [`read_mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.read_mmap_checked
    #[cfg(feature = "checked")]
    fn read_mem_checked(read: impl ReadNoStd, size: usize) -> anyhow::Result<MemCase<Self>>
    where
        Self: Checkable,
    {
        // SAFETY: the memory is zeroed before being passed to the reader, and
        // checked deserialization is sound on every input
        unsafe { read_mem_with(read, size, true, |mem| Self::deserialize_eps_checked(mem)) }
    }

    /// Loads a file into heap-allocated memory and ε-copy deserializes a data
    /// structure from it, returning a [`MemCase`] containing the data structure
    /// and the memory. Excess bytes are zeroed out.
    ///
    /// The data is stored with a [sufficient alignment] for this type, and it
    /// is validated as in [`deserialize_eps_checked`].
    ///
    /// The content of a regular file is read in chunks of 1 MiB, as in
    /// [`read_mem_checked`]. If you need it to be read with a single operation,
    /// without zeroing the memory first, use [`load_mem_unchecked`], which is
    /// unsafe and does not validate the data; [`load_mmap_checked`] is safe, and
    /// reads the content with a single operation into memory zeroed by the
    /// operating system.
    ///
    /// For a version using a generic [`std::io::Read`], see
    /// [`read_mem_checked`].
    ///
    /// Pipes and special files reporting a length of zero are read into memory
    /// until the end of the file before deserialization: thus, if `path` is a
    /// pipe, this method returns only after all its writers have closed it. If
    /// the length of the content is known, [`read_mem_checked`] can be used to
    /// read exactly the content.
    ///
    /// [sufficient alignment]: Deserialize#alignment
    /// [`deserialize_eps_checked`]: Self::deserialize_eps_checked
    /// [`read_mem_checked`]: Self::read_mem_checked
    /// [`load_mem_unchecked`]: Self::load_mem_unchecked
    /// [`load_mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mmap_checked
    #[cfg(all(feature = "checked", feature = "std"))]
    fn load_mem_checked(path: impl AsRef<Path>) -> anyhow::Result<MemCase<Self>>
    where
        Self: Checkable,
    {
        let (content, len) = open_content(path)?;
        Self::read_mem_checked(content, len)
    }

    /// Reads data from a reader into `mmap()`-allocated memory and ε-copy
    /// deserializes a data structure from it, returning a [`MemCase`]
    /// containing the data structure and the memory. Excess bytes are zeroed
    /// out.
    ///
    /// The data is stored with a [sufficient alignment] for this type, and it
    /// is validated as in [`deserialize_eps_checked`].
    ///
    /// The behavior of `mmap()` can be modified by passing some [`Flags`];
    /// otherwise, just pass `Flags::empty()`.
    ///
    /// The data is read directly into its final position with a single call to
    /// [`read_exact`].
    ///
    /// For a version using a file path, see [`load_mmap_checked`].
    ///
    /// Requires the `mmap` feature.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use epserde::prelude::*;
    /// let data = vec![1, 2, 3, 4, 5];
    /// let mut buffer = Vec::new();
    /// data.serialize_checked(&mut buffer)?;
    ///
    /// let mem_case =
    ///     <Vec<i32>>::read_mmap_checked(buffer.as_slice(), buffer.len(), Flags::empty())?;
    /// assert_eq!(**mem_case.uncase(), data);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// [sufficient alignment]: Deserialize#alignment
    /// [`deserialize_eps_checked`]: Self::deserialize_eps_checked
    /// [`load_mmap_checked`]: Self::load_mmap_checked
    /// [`read_exact`]: ReadNoStd::read_exact
    #[cfg(all(feature = "checked", feature = "mmap"))]
    fn read_mmap_checked(
        read: impl ReadNoStd,
        size: usize,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>>
    where
        Self: Checkable,
    {
        // SAFETY: anonymous memory mappings are zero-initialized, and checked
        // deserialization is sound on every input
        unsafe { read_mmap_with(read, size, flags, |mem| Self::deserialize_eps_checked(mem)) }
    }

    /// Loads a file into `mmap()`-allocated memory and ε-copy deserializes a
    /// data structure from it, returning a [`MemCase`] containing the data
    /// structure and the memory. Excess bytes are zeroed out.
    ///
    /// The data is stored with a [sufficient alignment] for this type, and it
    /// is validated as in [`deserialize_eps_checked`].
    ///
    /// The behavior of `mmap()` can be modified by passing some [`Flags`];
    /// otherwise, just pass `Flags::empty()`.
    ///
    /// The content of a regular file is read directly into its final position
    /// with a single read operation (or with as few as possible, if the
    /// operating system limits the number of bytes read by an operation).
    ///
    /// For a version using a generic [`std::io::Read`], see
    /// [`read_mmap_checked`].
    ///
    /// Requires the `mmap` feature.
    ///
    /// Pipes and special files reporting a length of zero are read into memory
    /// until the end of the file before deserialization: thus, if `path` is a
    /// pipe, this method returns only after all its writers have closed it. If
    /// the length of the content is known, [`read_mmap_checked`] can be used to
    /// read exactly the content.
    ///
    /// [sufficient alignment]: Deserialize#alignment
    /// [`deserialize_eps_checked`]: Self::deserialize_eps_checked
    /// [`read_mmap_checked`]: Self::read_mmap_checked
    #[cfg(all(feature = "checked", feature = "mmap", feature = "std"))]
    fn load_mmap_checked(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>>
    where
        Self: Checkable,
    {
        let (content, len) = open_content(path)?;
        Self::read_mmap_checked(content, len, flags)
    }

    /// Memory maps a file and ε-copy deserializes a data structure from it,
    /// returning a [`MemCase`] containing the data structure and the memory
    /// mapping.
    ///
    /// The content of the file is validated as in [`deserialize_eps_checked`].
    ///
    /// The behavior of `mmap()` can be modified by passing some [`Flags`];
    /// otherwise, just pass `Flags::empty()`.
    ///
    /// Requires the `mmap` feature.
    ///
    /// # Safety
    ///
    /// The only requirement is that the file must not be modified or truncated
    /// (by this or any other process) for as long as the returned [`MemCase`]
    /// exists, as the deserialized structure references the mapped memory (see
    /// [mmap's `with_file`'s documentation]). If this cannot be guaranteed, use
    /// [`load_mmap_checked`] or [`load_mem_checked`], which copy the file into
    /// private memory.
    ///
    /// [`deserialize_eps_checked`]: Self::deserialize_eps_checked
    /// [`load_mmap_checked`]: Self::load_mmap_checked
    /// [`load_mem_checked`]: Self::load_mem_checked
    /// [mmap's `with_file`'s documentation]: https://docs.rs/mmap-rs/latest/mmap_rs/struct.MmapOptions.html#method.with_file
    #[cfg(all(feature = "checked", feature = "mmap", feature = "std"))]
    unsafe fn mmap_checked(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>>
    where
        Self: Checkable,
    {
        // SAFETY: checked deserialization is sound on every input, and the
        // caller guarantees that the file is not modified or truncated while
        // mapped
        unsafe { mmap_with(path, flags, |mem| Self::deserialize_eps_checked(mem)) }
    }

    /// Unchecked version of [`deserialize_full_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`deserialize_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_full_checked
    /// [trait documentation]: Deserialize#safety
    #[allow(deprecated)]
    unsafe fn deserialize_full_unchecked(backend: &mut impl ReadNoStd) -> Result<Self> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::deserialize_full(backend) }
    }

    /// Unchecked version of [`deserialize_eps_checked`], whose documentation
    /// explains how to obtain a sufficiently aligned byte slice.
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`deserialize_eps_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_eps_checked
    /// [trait documentation]: Deserialize#safety
    #[allow(deprecated)]
    unsafe fn deserialize_eps_unchecked(backend: &'_ [u8]) -> Result<Self::DeserType<'_>> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::deserialize_eps(backend) }
    }

    /// Unchecked version of [`load_full_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`load_full_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_full_checked
    /// [trait documentation]: Deserialize#safety
    #[cfg(feature = "std")]
    #[allow(deprecated)]
    unsafe fn load_full_unchecked(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::load_full(path) }
    }

    /// Unchecked version of [`read_mem_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// The data is read directly into its final position with a single call to
    /// [`read_exact`].
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`read_mem_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.read_mem_checked
    /// [`read_exact`]: ReadNoStd::read_exact
    /// [trait documentation]: Deserialize#safety
    #[allow(deprecated)]
    unsafe fn read_mem_unchecked(
        read: impl ReadNoStd,
        size: usize,
    ) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::read_mem(read, size) }
    }

    /// Unchecked version of [`load_mem_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// The content of a regular file is read directly into its final position
    /// with a single read operation (or with as few as possible, if the
    /// operating system limits the number of bytes read by an operation).
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`load_mem_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mem_checked
    /// [trait documentation]: Deserialize#safety
    #[cfg(feature = "std")]
    #[allow(deprecated)]
    unsafe fn load_mem_unchecked(path: impl AsRef<Path>) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::load_mem(path) }
    }

    /// Unchecked version of [`read_mmap_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// The data is read directly into its final position with a single call to
    /// [`read_exact`].
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`read_mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.read_mmap_checked
    /// [`read_exact`]: ReadNoStd::read_exact
    /// [trait documentation]: Deserialize#safety
    #[cfg(feature = "mmap")]
    #[allow(deprecated)]
    unsafe fn read_mmap_unchecked(
        read: impl ReadNoStd,
        size: usize,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::read_mmap(read, size, flags) }
    }

    /// Unchecked version of [`load_mmap_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// The content of a regular file is read directly into its final position
    /// with a single read operation (or with as few as possible, if the
    /// operating system limits the number of bytes read by an operation).
    ///
    /// # Safety
    ///
    /// See the [trait documentation].
    ///
    /// [`load_mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.load_mmap_checked
    /// [trait documentation]: Deserialize#safety
    #[cfg(all(feature = "mmap", feature = "std"))]
    #[allow(deprecated)]
    unsafe fn load_mmap_unchecked(
        path: impl AsRef<Path>,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::load_mmap(path, flags) }
    }

    /// Unchecked version of [`mmap_checked`].
    ///
    /// This method does not validate the deserialized values, so it can be
    /// faster, but it must be used only on data coming from a correct
    /// serialization.
    ///
    /// # Safety
    ///
    /// See the [trait documentation] and [mmap's `with_file`'s documentation].
    ///
    /// [`mmap_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.mmap_checked
    /// [trait documentation]: Deserialize#safety
    /// [mmap's `with_file`'s documentation]: https://docs.rs/mmap-rs/latest/mmap_rs/struct.MmapOptions.html#method.with_file
    #[cfg(all(feature = "mmap", feature = "std"))]
    #[allow(deprecated)]
    unsafe fn mmap_unchecked(
        path: impl AsRef<Path>,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the safety requirements
        unsafe { Self::mmap(path, flags) }
    }

    /// Checks the header of serialized data.
    ///
    /// This method is used by the checked methods, and it is overridden by
    /// the blanket implementation of this trait. The soundness of checked
    /// deserialization does not depend on the header.
    #[doc(hidden)]
    fn __check_header(_backend: &mut impl ReadWithPos) -> Result<()> {
        Ok(())
    }

    /// Deprecated alias of [`deserialize_full_unchecked`].
    ///
    /// This is the method that implementations of this trait provide, and that
    /// the default implementation of [`deserialize_full_unchecked`] invokes.
    ///
    /// # Safety
    ///
    /// See [`deserialize_full_unchecked`].
    ///
    /// [`deserialize_full_unchecked`]: Self::deserialize_full_unchecked
    #[deprecated(
        since = "0.13.3",
        note = "use `deserialize_full_checked` or `deserialize_full_unchecked` instead"
    )]
    unsafe fn deserialize_full(backend: &mut impl ReadNoStd) -> Result<Self>;

    /// Deprecated alias of [`deserialize_eps_unchecked`].
    ///
    /// This is the method that implementations of this trait provide, and that
    /// the default implementation of [`deserialize_eps_unchecked`] invokes.
    ///
    /// # Safety
    ///
    /// See [`deserialize_eps_unchecked`].
    ///
    /// [`deserialize_eps_unchecked`]: Self::deserialize_eps_unchecked
    #[deprecated(
        since = "0.13.3",
        note = "use `deserialize_eps_checked` or `deserialize_eps_unchecked` instead"
    )]
    unsafe fn deserialize_eps(backend: &'_ [u8]) -> Result<Self::DeserType<'_>>;

    /// Deprecated alias of [`load_full_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`load_full_unchecked`].
    ///
    /// [`load_full_unchecked`]: Self::load_full_unchecked
    #[cfg(feature = "std")]
    #[deprecated(
        since = "0.13.3",
        note = "use `load_full_checked` or `load_full_unchecked` instead"
    )]
    unsafe fn load_full(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let file = std::fs::File::open(path).map_err(Error::FileOpenError)?;
        let mut buf_reader = BufReader::new(file);
        unsafe { Self::deserialize_full_unchecked(&mut buf_reader).map_err(|e| e.into()) }
    }

    /// Deprecated alias of [`read_mem_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`read_mem_unchecked`].
    ///
    /// [`read_mem_unchecked`]: Self::read_mem_unchecked
    #[deprecated(
        since = "0.13.3",
        note = "use `read_mem_checked` or `read_mem_unchecked` instead"
    )]
    unsafe fn read_mem(read: impl ReadNoStd, size: usize) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the Deserialize contract
        unsafe {
            read_mem_with(read, size, false, |mem| {
                Self::deserialize_eps_unchecked(mem)
            })
        }
    }

    /// Deprecated alias of [`load_mem_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`load_mem_unchecked`].
    ///
    /// [`load_mem_unchecked`]: Self::load_mem_unchecked
    #[cfg(feature = "std")]
    #[deprecated(
        since = "0.13.3",
        note = "use `load_mem_checked` or `load_mem_unchecked` instead"
    )]
    unsafe fn load_mem(path: impl AsRef<Path>) -> anyhow::Result<MemCase<Self>> {
        let (content, len) = open_content(path)?;
        unsafe { Self::read_mem_unchecked(content, len) }
    }

    /// Deprecated alias of [`read_mmap_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`read_mmap_unchecked`].
    ///
    /// [`read_mmap_unchecked`]: Self::read_mmap_unchecked
    #[cfg(feature = "mmap")]
    #[deprecated(
        since = "0.13.3",
        note = "use `read_mmap_checked` or `read_mmap_unchecked` instead"
    )]
    unsafe fn read_mmap(
        read: impl ReadNoStd,
        size: usize,
        flags: Flags,
    ) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the Deserialize contract
        unsafe {
            read_mmap_with(read, size, flags, |mem| {
                Self::deserialize_eps_unchecked(mem)
            })
        }
    }

    /// Deprecated alias of [`load_mmap_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`load_mmap_unchecked`].
    ///
    /// [`load_mmap_unchecked`]: Self::load_mmap_unchecked
    #[cfg(all(feature = "mmap", feature = "std"))]
    #[deprecated(
        since = "0.13.3",
        note = "use `load_mmap_checked` or `load_mmap_unchecked` instead"
    )]
    unsafe fn load_mmap(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>> {
        let (content, len) = open_content(path)?;
        unsafe { Self::read_mmap_unchecked(content, len, flags) }
    }

    /// Deprecated alias of [`mmap_unchecked`].
    ///
    /// # Safety
    ///
    /// See [`mmap_unchecked`].
    ///
    /// [`mmap_unchecked`]: Self::mmap_unchecked
    #[cfg(all(feature = "mmap", feature = "std"))]
    #[deprecated(
        since = "0.13.3",
        note = "use `mmap_checked` or `mmap_unchecked` instead"
    )]
    unsafe fn mmap(path: impl AsRef<Path>, flags: Flags) -> anyhow::Result<MemCase<Self>> {
        // SAFETY: the caller guarantees the Deserialize contract and the
        // requirements of memory mapping
        unsafe { mmap_with(path, flags, |mem| Self::deserialize_eps_unchecked(mem)) }
    }
}

/// Opens a file, returning it with its length, and checking that the length
/// fits the current architecture.
///
/// The length is that of the open file, so it is correct also if the path is
/// concurrently associated with another file.
#[cfg(feature = "std")]
fn open_with_len(path: impl AsRef<Path>) -> anyhow::Result<(std::fs::File, usize)> {
    let file = std::fs::File::open(path).map_err(Error::FileOpenError)?;
    let file_len = file.metadata().map_err(Error::FileOpenError)?.len();
    anyhow::ensure!(
        file_len <= isize::MAX as u64,
        "File too large for the current architecture (longer than isize::MAX)"
    );
    Ok((file, file_len as usize))
}

/// The content of a reader, stored in chunks.
///
/// Reading from this structure frees the chunks as soon as they have been
/// read.
#[cfg(feature = "std")]
struct Chunks {
    /// The chunks that have not been entirely read.
    chunks: std::collections::VecDeque<Vec<u8>>,
    /// The number of bytes of the first chunk that have been read.
    pos: usize,
}

#[cfg(feature = "std")]
impl Chunks {
    /// The length of the first chunk.
    const MIN_LEN: usize = 1 << 16;
    /// The maximum length of a chunk: chunks are large, so that allocators
    /// return their memory to the operating system when they are freed.
    const MAX_LEN: usize = 1 << 24;

    /// Reads all data from the given reader, returning it with its length.
    fn read_from(mut read: impl std::io::Read) -> std::io::Result<(Self, usize)> {
        let mut chunks = std::collections::VecDeque::new();
        let mut len = 0;
        let mut max_len = Self::MIN_LEN;
        loop {
            let mut chunk = Vec::with_capacity(max_len);
            let mut take = std::io::Read::take(&mut read, max_len as u64);
            let chunk_len = std::io::Read::read_to_end(&mut take, &mut chunk)?;
            if chunk_len != 0 {
                chunks.push_back(chunk);
                len += chunk_len;
            }
            if chunk_len < max_len {
                return Ok((Self { chunks, pos: 0 }, len));
            }
            max_len = (2 * max_len).min(Self::MAX_LEN);
        }
    }
}

#[cfg(feature = "std")]
impl std::io::Read for Chunks {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(chunk) = self.chunks.front() else {
            return Ok(0);
        };
        let len = buf.len().min(chunk.len() - self.pos);
        buf[..len].copy_from_slice(&chunk[self.pos..self.pos + len]);
        self.pos += len;
        if self.pos == chunk.len() {
            self.chunks.pop_front();
            self.pos = 0;
        }
        Ok(len)
    }
}

/// Opens a file for loading its whole content, returning a reader of its
/// content with the content's length.
///
/// Pipes and some special files report a length of zero: in this case, the
/// content is read into memory to know its length. The memory is freed while
/// the content is read from the returned reader, so a loader copying the
/// content into newly allocated memory does not use twice the memory.
#[cfg(feature = "std")]
fn open_content(path: impl AsRef<Path>) -> anyhow::Result<(Box<dyn std::io::Read>, usize)> {
    let (file, file_len) = open_with_len(path)?;
    if file_len != 0 {
        return Ok((Box::new(file), file_len));
    }
    let (content, len) = Chunks::read_from(file)?;
    Ok((Box::new(content), len))
}

/// Inner trait to implement deserialization of a type.
///
/// This trait exists to separate the user-facing [`Deserialize`] trait from the
/// low-level deserialization mechanisms of [`DeserInner::_deser_full_inner`]
/// and [`DeserInner::_deser_eps_inner`]. Moreover, it makes it possible to
/// behave slightly differently at the top of the recursion tree (e.g., to check
/// the endianness marker), and to prevent the user from modifying the methods
/// in [`Deserialize`].
///
/// The [`__check_covariance`] method guarantees that the deserialization type
/// associated with this type is covariant in its lifetime parameter, which is
/// necessary for the safety of the inner workings of [`MemCase`].
///
/// The user should not implement this trait directly, but rather derive it.
///
/// # Safety
///
/// See [`Deserialize`].
///
/// [`__check_covariance`]: Self::__check_covariance
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be deserialized by ε-serde, as it does not implement `DeserInner`",
    label = "`{Self}` does not implement `DeserInner`",
    note = "types deriving `Epserde` implement `SerInner` and `DeserInner`; the standard types supported by ε-serde implement them when their type parameters do"
)]
pub trait DeserInner: Sized {
    /// The deserialization type associated with this type. It can be retrieved
    /// conveniently with the alias [`DeserType`].
    type DeserType<'a>;

    /// Internal method for checking the covariance of [`DeserType`].
    ///
    /// [`MemCase::uncase`] transmutes `DeserType<'static, S>` to
    /// `DeserType<'a, S>`, which is only sound if [`DeserType`] is covariant in
    /// its lifetime parameter.
    ///
    /// This method enforces that invariant: the only safe, returning
    /// implementation is `{ proof }`, which compiles only when [`DeserType`] is
    /// covariant. This happens because [`CovariantProof<T>`] is covariant in
    /// `T`, so an implicit coercion from `CovariantProof<DeserType<'long>>` to
    /// `CovariantProof<DeserType<'short>>` is only possible when
    /// `DeserType<'long>` is a subtype of `DeserType<'short>`, which is the
    /// definition of covariance.
    ///
    /// Note that [`PhantomData`] evades this check even if its parameters are
    /// contravariant or invariant because its [`DeserType`] is `Self`. Since it
    /// is a zero-sized type, it is safe to ignore its variance for our
    /// purposes. This means, however, that some types might be judged, say,
    /// invariant by compiler (e.g., if they contains a `PhantomData<Cell<T>>`)
    /// even if they pass this check.
    ///
    /// For structures where the compiler cannot see through associated-type
    /// projections, the body must be `unsafe { core::mem::transmute(proof) }`
    /// with a safety comment justifying covariance compositionally. The method
    /// [`__check_type_covariance`] should be called when relying on the
    /// covariance of field types, as the call will detect at runtime
    /// non-returning implementations (`todo!()`, `panic!()`,
    /// `unimplemented!()`, `loop {}`, etc.).
    ///
    /// All implementations must be `#[inline(always)]` to ensure that the
    /// covariance check has no cost.
    ///
    /// Two ready-made implementations are provided as macros:
    /// - [`check_covariance!()`]: the safe `{ proof }` body, for types whose
    ///   `DeserType` is a concrete covariant type;
    /// - [`unsafe_assume_covariance!()`]: the `unsafe` transmute body, for
    ///   generic containers that are compositionally covariant.
    ///
    /// [`MemCase::uncase`]: crate::deser::MemCase::uncase
    /// [`CovariantProof<T>`]: crate::deser::CovariantProof
    /// [`PhantomData`]: core::marker::PhantomData
    fn __check_covariance<'__long: '__short, '__short>(
        proof: CovariantProof<Self::DeserType<'__long>>,
    ) -> CovariantProof<Self::DeserType<'__short>>;

    /// Returns an alignment (in bytes) sufficient for the ε-copy
    /// deserialization of this type.
    ///
    /// If the serialized form of an instance of this type is stored at an
    /// address that is a multiple of the returned value, ε-copy deserialization
    /// will not return an [alignment error] (see the documentation of
    /// [`deserialize_eps_checked`]). The returned value is a power of two, so
    /// it can be used to allocate memory. It might be larger than necessary, as
    /// it does not depend on the instance (e.g., on the variant of an enum).
    ///
    /// An alignment is necessary only for the data referenced by the
    /// deserialized instance:
    ///
    /// - primitive types are copied, so the returned value is one;
    ///
    /// - other zero-copy types are referenced, so the returned value is the
    ///   maximum between [`align_of`] and [`PadTo::pad_to`];
    ///
    /// - vectors, boxed slices, and arrays of zero-copy elements are
    ///   referenced, too, so the returned value is the maximum between
    ///   [`align_of`] and [`PadTo::pad_to`] on the type of the elements, also
    ///   when it is a primitive type;
    ///
    /// - for all other deep-copy types, the returned value is the maximum of
    ///   the values returned by this method on the types of the fields or of
    ///   the elements (or one, if there are none): the alignment of the type
    ///   itself is not relevant, as it does not concern the serialized data;
    ///
    /// - smart pointers return the value of the type they point to.
    ///
    /// All standard types and all types deriving `Epserde` implement this
    /// method. The default implementation returns [`align_of`], which might be
    /// *insufficient*, as it does not consider the types of the fields: if you
    /// implement this trait manually you should implement this method, too, as
    /// otherwise the value returned for your type, and for the types containing
    /// it, might be insufficient. The default implementation will be removed in
    /// the next breaking release.
    ///
    /// In a manual implementation, use the value returned by this method on the
    /// types on which you call the deserialization methods of this trait. If
    /// the deserialized instance contains a reference to a slice of elements of
    /// type `T`, use `<Vec<T>>::eps_align_of()`: the value for `T` might be
    /// insufficient, as it concerns the deserialization of a single value.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use epserde::prelude::*;
    /// // The serialized data contains just the elements of a vector
    /// assert_eq!(<Vec<u8>>::eps_align_of(), 1);
    /// assert_eq!(<Vec<u128>>::eps_align_of(), 16);
    /// assert_eq!(<Option<Vec<u128>>>::eps_align_of(), 16);
    /// // Primitive types are copied
    /// assert_eq!(u128::eps_align_of(), 1);
    /// assert_eq!(<Option<u128>>::eps_align_of(), 1);
    /// ```
    ///
    /// [alignment error]: Error::AlignmentError
    /// [`deserialize_eps_checked`]: https://docs.rs/epserde/latest/epserde/deser/trait.Deserialize.html#method.deserialize_eps_checked
    /// [`align_of`]: core::mem::align_of
    /// [`PadTo::pad_to`]: crate::traits::PadTo::pad_to
    fn eps_align_of() -> usize {
        align_of::<Self>()
    }

    /// # Safety
    ///
    /// See the documentation of [`Deserialize`].
    unsafe fn _deser_full_inner(backend: &mut impl ReadWithPos) -> Result<Self>;

    /// # Safety
    ///
    /// See the documentation of [`Deserialize`].
    unsafe fn _deser_eps_inner<'a>(backend: &mut SliceWithPos<'a>) -> Result<Self::DeserType<'a>>;
}

/// Marker trait identifying types that are a fixed point of deserialization
/// (types `T` whose [`DeserType`] is `T` itself for every lifetime).
///
/// The derive emits an assertion against this trait when a type parameter is
/// both ε-copy and full-copy (it appears in a field marked
/// `#[epserde(force_full_copy)]` and in an unmarked field). The
/// (de)serialization code compiles only when `T` satisfies this trait, and the
/// `#[diagnostic::on_unimplemented]` attribute below surfaces an actionable
/// hint when the user has not supplied the required bound.
///
/// The derive emits a bound of the form `<T as DeserInner>::DeserType<'_>:
/// EitherFullOrEpsCopy<T>` for each conflicting parameter, so that when the
/// equality fails the blanket impl `impl<T> EitherFullOrEpsCopy<T> for T` does
/// not apply and rustc reports `EitherFullOrEpsCopy<T>` as unimplemented. The
/// `#[diagnostic::on_unimplemented]` attribute below then suggests the bound
/// that fixes the issue.
///
/// [`DeserType`]: DeserInner::DeserType
#[diagnostic::on_unimplemented(
    message = "type parameter `{T}` is both full-copy and ε-copy (it appears both in a field marked `#[epserde(force_full_copy)]` and in an unmarked field)",
    label = "this occurrence of `{T}` in an ε-copy field conflicts with its use in a full-copy field",
    note = "consider restricting type parameter `{T}` with `{T}: for<'a> DeserInner<DeserType<'a> = {T}>`",
    note = "alternatively, mark the ε-copy field with `#[epserde(force_full_copy)]`",
    note = "alternatively, pin the parameter to full-copy with `#[epserde(full_copy({T}))]` on the type"
)]
pub trait EitherFullOrEpsCopy<T: ?Sized> {}

impl<T: ?Sized> EitherFullOrEpsCopy<T> for T {}

/// Marker trait asserting that a type parameter used as a (possibly nested)
/// element of a literal vector, boxed slice, or array in an ε-copy field is
/// deep-copy, as required for ε-copy stability.
///
/// The derive emits an assertion against this trait for every type parameter
/// that occurs as the direct element of a literal `Vec<…>`, `Box<[…]>`, or `[…;
/// N]` inside an unmarked field. Were such a parameter zero-copy, the
/// containing sequence would ε-copy deserialize to a slice reference (`&[…]`),
/// a type not expressible as the original sequence; the parameter is therefore
/// forced to be deep-copy.
///
/// The blanket impl applies to every [`DeepCopy`] type, so the assertion holds
/// as soon as the user supplies the required bound. Alternatively, the
/// requirement is lifted by full-copy deserializing the offending field, either
/// with the field-level `#[epserde(force_full_copy)]` marker or, when the
/// parameter is that field's only ε-copy occurrence, by pinning the parameter
/// with the type-level `#[epserde(full_copy(...))]` attribute. The
/// `#[diagnostic::do_not_recommend]` attribute keeps the compiler from
/// reporting the missing `DeepCopy` bound as the root cause, so the
/// `#[diagnostic::on_unimplemented]` message below is what surfaces.
#[diagnostic::on_unimplemented(
    message = "type parameter `{Self}` must be deep-copy: it occurs as an element of a vector, boxed slice, or array in an ε-copy field",
    label = "if `{Self}` were zero-copy, this field would ε-copy deserialize to a slice reference, a type not expressible in the source",
    note = "consider restricting type parameter `{Self}` with trait `DeepCopy` (more targeted)",
    note = "alternatively, mark the field with `#[epserde(force_full_copy)]`",
    note = "alternatively, pin `{Self}` to full-copy with `#[epserde(full_copy({Self}))]` on the type, which makes `{Self}` full-copy in every field"
)]
pub trait DeepCopyInSeq {}

#[diagnostic::do_not_recommend]
impl<T: crate::traits::DeepCopy> DeepCopyInSeq for T {}

/// Marker trait witnessing that a field actual deserialization type matches the
/// slot the derive places for it in [`DeserType`]. Used to diagnose a
/// `#[epserde(full_copy(...))]` parameter that a field ε-copy deserializes.
///
/// The type-level `#[epserde(full_copy(T))]` attribute removes `T` from the
/// [`DeserType`] substitution set, leaving it verbatim. This is sound only when
/// the field type that carries `T` actually deserializes it full-copy (so its
/// own `DeserType` keeps `T` verbatim). When instead the field type
/// deserializes `T` ε-copy the slot the derive emits disagrees with the field's
/// real deserialization type, producing a raw slot mismatch.
///
/// For every ε-copy field that contains a `full_copy(...)`-pinned parameter the
/// derive emits an assertion `<Field as DeserInner>::DeserType<'_>:
/// FullCopyConsistent<Slot>`, where `Slot` is the field's slot in
/// [`DeserType`]. The blanket impl `impl<T> FullCopyConsistent<T> for T` makes
/// the bound hold exactly when the two coincide (so a legitimately full-copy
/// field is silent); otherwise it does not apply and the
/// `#[diagnostic::on_unimplemented]` message below points at the fix instead of
/// leaving the user with rustc's raw slot mismatch.
///
/// [`DeserType`]: DeserInner::DeserType
#[diagnostic::on_unimplemented(
    message = "a field deserialization type is inconsistent with `#[epserde(full_copy(...))]`",
    label = "a parameter pinned by `#[epserde(full_copy(...))]` is ε-copy deserialized by this field",
    note = "the field ε-copy deserializes to `{Self}`, but `#[epserde(full_copy(...))]` requires `{Expected}`",
    note = "consider removing that parameter from `#[epserde(full_copy(...))]`",
    note = "alternatively, mark this field with `#[epserde(force_full_copy)]`"
)]
pub trait FullCopyConsistent<Expected: ?Sized> {}

impl<T: ?Sized> FullCopyConsistent<T> for T {}

/// Blanket implementation that prevents the user from overwriting the methods
/// in [`Deserialize`].
///
/// This implementation [checks the header] written by the blanket
/// implementation of [`crate::ser::Serialize`] and then delegates to
/// [`DeserInner::_deser_full_inner`] or [`DeserInner::_deser_eps_inner`].
///
/// [checks the header]: check_header
impl<T: SerInner<SerType: TypeHash + AlignHash> + DeserInner> Deserialize for T {
    /// # Safety
    ///
    /// See the documentation of [`Deserialize`].
    unsafe fn deserialize_full(backend: &mut impl ReadNoStd) -> Result<Self> {
        let mut backend = ReaderWithPos::new(backend);
        check_header::<Self>(&mut backend)?;
        unsafe { Self::_deser_full_inner(&mut backend) }
    }

    /// # Safety
    ///
    /// See the documentation of [`Deserialize`].
    unsafe fn deserialize_eps(backend: &'_ [u8]) -> Result<Self::DeserType<'_>> {
        let mut backend = SliceWithPos::new(backend);
        check_header::<Self>(&mut backend)?;
        unsafe { Self::_deser_eps_inner(&mut backend) }
    }

    fn __check_header(backend: &mut impl ReadWithPos) -> Result<()> {
        check_header::<Self>(backend)
    }
}

/// Common header check code for both ε-copy and full-copy deserialization.
///
/// Must be kept in sync with [`crate::ser::write_header`].
pub fn check_header<T: SerInner<SerType: TypeHash + AlignHash>>(
    backend: &mut impl ReadWithPos,
) -> Result<()> {
    let (self_type_hash, self_align_hash) = header_hashes::<T::SerType>();
    check_header_with(
        backend,
        self_type_hash,
        self_align_hash,
        core::any::type_name::<T>(),
        core::any::type_name::<T::SerType>(),
    )
}

/// Checks the header given the hashes of the serialization type, and the names
/// of the type and of the serialization type.
///
/// This function does not depend on the type, so it is compiled just once for
/// each backend.
fn check_header_with(
    backend: &mut impl ReadWithPos,
    self_type_hash: [u8; 32],
    self_align_hash: [u8; 32],
    self_type_name: &str,
    self_ser_type_name: &str,
) -> Result<()> {
    // SAFETY (for all the unsafe blocks in this function): the header
    // contains only primitive values and a byte sequence, which are valid
    // for any bit pattern, so the validity hazard that makes deserialization
    // unsafe cannot arise; this is why this function can be safe.

    /// Reads the serialized type name, which is diagnostic data possibly
    /// coming from a foreign file, without assuming it is valid UTF-8 and
    /// without letting its length prefix drive an unbounded allocation:
    /// the stream is consumed entirely, but only a bounded prefix of the
    /// name is kept.
    fn read_type_name(backend: &mut impl ReadWithPos) -> Result<String> {
        const MAX_NAME_LEN: usize = 8192;
        let len = unsafe { usize::_deser_full_inner(backend) }?;
        let mut name = Vec::with_capacity(len.min(MAX_NAME_LEN));
        let mut buf = [0u8; 256];
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(buf.len());
            backend.read_exact(&mut buf[..chunk])?;
            let keep = chunk.min(MAX_NAME_LEN.saturating_sub(name.len()));
            name.extend_from_slice(&buf[..keep]);
            remaining -= chunk;
        }
        Ok(String::from_utf8_lossy(&name).into_owned())
    }

    let magic = unsafe { u64::_deser_full_inner(backend)? };
    match magic {
        MAGIC => Ok(()),
        MAGIC_REV => Err(Error::EndiannessMismatch),
        magic => Err(Error::InvalidMagicCookie(magic)),
    }?;

    let major = unsafe { u16::_deser_full_inner(backend)? };
    if major != VERSION.0 {
        return Err(Error::MajorVersionMismatch(major));
    }
    let minor = unsafe { u16::_deser_full_inner(backend)? };
    if minor > VERSION.1 {
        return Err(Error::MinorVersionMismatch(minor));
    };

    let usize_size = unsafe { u8::_deser_full_inner(backend)? };
    let usize_size = usize_size as usize;
    let native_usize_size = core::mem::size_of::<usize>();
    if usize_size != native_usize_size {
        return Err(Error::UsizeSizeMismatch(usize_size));
    };

    let ser_type_hash = unsafe { <[u8; 32]>::_deser_full_inner(backend)? };
    let ser_align_hash = unsafe { <[u8; 32]>::_deser_full_inner(backend)? };

    if ser_type_hash != self_type_hash {
        // Do not let a failing name read mask the mismatch diagnostic.
        let ser_type_name = read_type_name(backend).unwrap_or_else(|_| "<unreadable>".to_string());
        return Err(Error::TypeHashMismatch {
            ser_type_name,
            ser_type_hash: Box::new(Hash256(ser_type_hash)),
            self_type_name: self_type_name.to_string(),
            self_ser_type_name: self_ser_type_name.to_string(),
            self_type_hash: Box::new(Hash256(self_type_hash)),
        });
    }
    if ser_align_hash != self_align_hash {
        // Do not let a failing name read mask the mismatch diagnostic.
        let ser_type_name = read_type_name(backend).unwrap_or_else(|_| "<unreadable>".to_string());
        return Err(Error::AlignHashMismatch {
            ser_type_name,
            ser_align_hash: Box::new(Hash256(ser_align_hash)),
            self_type_name: self_type_name.to_string(),
            self_ser_type_name: self_ser_type_name.to_string(),
            self_align_hash: Box::new(Hash256(self_align_hash)),
        });
    }

    // Consume the type name to position the stream at the body.
    let _ = read_type_name(backend)?;

    Ok(())
}

/// A helper trait that makes it possible to implement differently
/// deserialization for [`crate::traits::ZeroCopy`] and
/// [`crate::traits::DeepCopy`] types. See [`crate::traits::CopyType`] for more
/// information.
#[diagnostic::on_unimplemented(
    message = "the elements of `{Self}` cannot be deserialized by ε-serde, as their type implements neither `ZeroCopy` nor `DeepCopy`",
    label = "the element type of `{Self}` implements neither `ZeroCopy` nor `DeepCopy`",
    note = "the element type must implement `CopyType` (e.g., by deriving `Epserde`), and the other traits required by `ZeroCopy` or `DeepCopy`"
)]
pub trait DeserHelper<T: CopySelector> {
    /// The type returned by full-copy deserialization (an owned instance).
    type FullType;
    /// The type returned by ε-copy deserialization for lifetime `'a`.
    type DeserType<'a>;

    /// Returns the value of [`DeserInner::eps_align_of`].
    ///
    /// The default implementation returns [`align_of`], which might be
    /// insufficient, and will be removed in the next breaking release.
    ///
    /// [`align_of`]: core::mem::align_of
    fn _eps_align_of_impl() -> usize {
        align_of::<Self::FullType>()
    }

    /// # Safety
    ///
    /// See the documentation of [`Deserialize`].
    unsafe fn _deser_full_inner_impl(backend: &mut impl ReadWithPos) -> Result<Self::FullType>;

    /// # Safety
    ///
    /// See the documentation of [`Deserialize`].
    unsafe fn _deser_eps_inner_impl<'a>(
        backend: &mut SliceWithPos<'a>,
    ) -> Result<Self::DeserType<'a>>;
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;

    #[test]
    fn test_chunks() -> anyhow::Result<()> {
        const MIN_LEN: usize = Chunks::MIN_LEN;
        for len in [
            0,
            1,
            MIN_LEN - 1,
            MIN_LEN,
            MIN_LEN + 1,
            3 * MIN_LEN,
            10 * MIN_LEN + 5,
        ] {
            let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let (mut chunks, chunks_len) = Chunks::read_from(&data[..])?;
            assert_eq!(chunks_len, len);
            let left = |chunks: &Chunks| chunks.chunks.iter().map(Vec::len).sum::<usize>();
            assert_eq!(left(&chunks), len);
            // The first two chunks are freed after they have been read
            let mut read = vec![0; len.min(3 * MIN_LEN)];
            std::io::Read::read_exact(&mut chunks, &mut read)?;
            assert_eq!(left(&chunks), len - read.len());
            std::io::Read::read_to_end(&mut chunks, &mut read)?;
            assert!(read == data);
            assert!(chunks.chunks.is_empty());
        }
        Ok(())
    }
}
