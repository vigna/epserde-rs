/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// The examples in the README use all the default features
#![cfg_attr(any(all(feature = "std", feature = "mmap", feature = "derive"), not(doctest)), doc = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")))]
#![deny(unconditional_recursion)]
#![cfg_attr(not(feature = "std"), no_std)]
#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(feature = "derive")]
pub use epserde_derive::{Epserde, TypeInfo};

pub mod checked;
pub mod deser;

pub mod impls;
pub mod ser;
pub mod traits;
pub mod utils;

/// Re-exports of the traits, types, and macros commonly needed to use ε-serde.
///
/// Glob-import it (`use epserde::prelude::*;`) to bring the (de)serialization
/// traits and helpers into scope.
pub mod prelude {
    pub use crate::deser;
    pub use crate::deser::Checked;
    pub use crate::deser::DeserEpsHelper;
    pub use crate::deser::DeserEpsInner;
    pub use crate::deser::DeserFullHelper;
    pub use crate::deser::DeserFullInner;
    pub use crate::deser::DeserHelper;
    pub use crate::deser::DeserType;
    pub use crate::deser::Deserialize;
    pub use crate::deser::DeserializeEps;
    pub use crate::deser::DeserializeFull;
    pub use crate::deser::Flags;
    pub use crate::deser::HasDeserType;
    pub use crate::deser::MemCase;
    pub use crate::deser::Mode;
    pub use crate::deser::ReadWithPos;
    pub use crate::deser::SliceWithPos;
    pub use crate::deser::Unchecked;
    pub use crate::impls::iter::SerIter;
    pub use crate::ser;
    pub use crate::ser::SerHelper;
    pub use crate::ser::SerInner;
    pub use crate::ser::Serialize;
    pub use crate::traits::*;
    #[allow(unused_imports)] // with some features utils is empty
    pub use crate::utils::*;
    #[cfg(feature = "derive")]
    pub use epserde_derive::Epserde;
    pub use {crate::Aligned16, crate::Aligned64};
}

/// (Major, Minor) version of the file format, which follows semantic versioning.
pub const VERSION: (u16, u16) = (2, 0);

/// Magic cookie, also used as endianness marker.
///
/// The value is defined with a fixed (little-endian) byte order, so it is the
/// same number on every platform. Since it is serialized in native byte order,
/// a file written on a platform with the opposite endianness is read back as
/// [`MAGIC_REV`]. Defining it with `from_ne_bytes` would instead make the
/// marker ineffective: the two native conversions would cancel out, every
/// platform would write the same bytes, and every platform would read them
/// back as its own [`MAGIC`].
pub const MAGIC: u64 = u64::from_le_bytes(*b"epserde ");
/// What we will read if the endianness is mismatched.
pub const MAGIC_REV: u64 = MAGIC.swap_bytes();

/// A 16-byte (128-bit) aligned type.
///
/// This is useful for creating [`AlignedCursor`] and [`MemBackend::Memory`]
/// instances with 128-bit alignment.
///
/// [`AlignedCursor`]: crate::utils::AlignedCursor
/// [`MemBackend::Memory`]: crate::deser::MemBackend::Memory
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
#[cfg_attr(feature = "mem_dbg", mem_size(flat))]
#[repr(align(16))]
pub struct Aligned16(pub [u8; 16]);

/// A 64-byte (512-bit) aligned type.
///
/// This is useful for creating [`AlignedCursor`] and [`MemBackend::Memory`]
/// instances with 512-bit alignment.
///
/// [`AlignedCursor`]: crate::utils::AlignedCursor
/// [`MemBackend::Memory`]: crate::deser::MemBackend::Memory
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
#[cfg_attr(feature = "mem_dbg", mem_size(flat))]
#[repr(align(64))]
pub struct Aligned64(pub [u8; 64]);

impl Default for Aligned64 {
    fn default() -> Self {
        Aligned64([0u8; 64])
    }
}

/// Computes the padding needed for alignment, that is, the smallest
/// number such that `value + pad_align_to(value, pad_to)` is a multiple
/// of `pad_to`.
///
/// A `pad_to` equal to zero (the [`PadTo`] value of
/// zero-sized types) requests no alignment and returns zero.
///
/// # Panics
///
/// Panics if `pad_to` is neither zero nor a power of two.
///
/// [`PadTo`]: crate::traits::PadTo
pub const fn pad_align_to(value: usize, pad_to: usize) -> usize {
    assert!(pad_to == 0 || pad_to.is_power_of_two());
    value.wrapping_neg() & pad_to.saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::pad_align_to;

    #[test]
    fn test_pad_align_to() {
        assert_eq!(7 + pad_align_to(7, 8), 8);
        assert_eq!(8 + pad_align_to(8, 8), 8);
        assert_eq!(9 + pad_align_to(9, 8), 16);
        assert_eq!(36 + pad_align_to(36, 16), 48);
    }

    #[test]
    #[should_panic]
    fn test_pad_align_to_rejects_non_power_of_two() {
        let _ = pad_align_to(2, 3);
    }
}
