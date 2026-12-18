/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! A cursor over a byte slice keeping track of the current position.

use super::*;
use crate::prelude::*;

/// `std::io::Cursor`-like structure for deserialization that does not
/// depend on [`std`].
///
/// Hand-written [`DeserEpsInner`] implementations can read the still-unread
/// backing bytes with `data()` starting at the current position `pos()`, and
/// advance the cursor with `skip()`, to build ε-copy references into the
/// backing slice.
///
/// [`DeserEpsInner`]: super::DeserEpsInner
///
/// [`std`]: https://doc.rust-lang.org/std/
#[derive(Debug, Clone)]
#[cfg_attr(feature = "mem_dbg", derive(mem_dbg::MemDbg, mem_dbg::MemSize))]
pub struct SliceWithPos<'a> {
    /// The still-unread suffix of the backing slice; its first byte is at
    /// position `pos`.
    pub(crate) data: &'a [u8],
    /// The number of bytes already consumed from the start of the backing
    /// slice.
    pub(crate) pos: usize,
    /// Whether the backend is in checked mode (see
    /// [`ReadWithPos::is_checked`]).
    pub(crate) checked: bool,
}

impl<'a> SliceWithPos<'a> {
    /// Returns a new [`SliceWithPos`] reading from `backend`, positioned at its
    /// start.
    pub const fn new(backend: &'a [u8]) -> Self {
        Self {
            data: backend,
            pos: 0,
            checked: false,
        }
    }

    /// Returns a new [`SliceWithPos`] in checked mode reading from `backend`,
    /// positioned at its start.
    ///
    /// Hand-written deserialization code that, while deserializing in checked
    /// mode, creates a backend (e.g., for part of its input) must create it in
    /// checked mode: see [`ReadWithPos::is_checked`].
    pub const fn new_checked(backend: &'a [u8]) -> Self {
        Self {
            data: backend,
            pos: 0,
            checked: true,
        }
    }

    /// Returns the still-unread suffix of the backing slice.
    ///
    /// Its first byte is at the current position `pos()`.
    #[inline(always)]
    pub const fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Returns the number of bytes already consumed from the start of the
    /// backing slice.
    #[inline(always)]
    pub const fn pos(&self) -> usize {
        self.pos
    }

    /// Advances the position by `bytes`, discarding them.
    ///
    /// Returns [`Error::ReadError`] if fewer than `bytes` bytes remain.
    ///
    /// [`Error::ReadError`]: super::Error::ReadError
    pub fn skip(&mut self, bytes: usize) -> deser::Result<()> {
        self.data = self.data.get(bytes..).ok_or(Error::ReadError)?;
        self.pos += bytes;
        Ok(())
    }
}

impl ReadNoStd for SliceWithPos<'_> {
    #[inline(always)]
    fn read_exact(&mut self, buf: &mut [u8]) -> deser::Result<()> {
        let len = buf.len();
        if len > self.data.len() {
            return Err(Error::ReadError);
        }
        buf.copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        self.pos += len;
        Ok(())
    }
}

impl ReadWithPos for SliceWithPos<'_> {
    fn pos(&self) -> usize {
        self.pos
    }

    #[inline(always)]
    fn is_checked(&self) -> bool {
        self.checked
    }

    #[inline(always)]
    fn __remaining_hint(&self) -> Option<usize> {
        Some(self.data.len())
    }

    fn skip_padding<T: PadTo>(&mut self) -> deser::Result<()> {
        // Zero-sized types, whose PAD_TO is zero, have no padding
        self.skip(crate::pad_align_to(self.pos, T::PAD_TO))
    }

    /// Pads the cursor to the correct alignment.
    ///
    /// Note that this method also checks that the absolute memory position is
    /// properly aligned.
    fn align<T: PadTo>(&mut self) -> deser::Result<()> {
        let pad_to = T::PAD_TO;
        // Zero-sized types impose no alignment
        if pad_to == 0 {
            return Ok(());
        }
        // Skip bytes as needed
        let padding = crate::pad_align_to(self.pos, pad_to);
        self.skip(padding)?;
        // Check that the ptr is indeed aligned
        if self.data.as_ptr() as usize % pad_to != 0 {
            Err(Error::AlignmentError)
        } else {
            Ok(())
        }
    }
}
