/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! A cursor over a byte slice keeping track of the current position.

use super::*;
use crate::prelude::*;
use core::marker::PhantomData;
use mode::sealed;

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
pub struct SliceWithPos<'a, M: Mode = Checked> {
    /// The still-unread suffix of the backing slice; its first byte is at
    /// position `pos`.
    pub(crate) data: &'a [u8],
    /// The number of bytes already consumed from the start of the backing
    /// slice.
    pub(crate) pos: usize,
    /// The mode of the backend (see [`ReadWithPos::is_checked`]).
    _mode: PhantomData<M>,
}

impl<'a> SliceWithPos<'a, Checked> {
    /// Returns a new [`SliceWithPos`] in checked mode reading from `backend`,
    /// positioned at its start.
    pub const fn new(backend: &'a [u8]) -> Self {
        Self::in_mode(backend)
    }
}

impl<'a> SliceWithPos<'a, Unchecked> {
    /// Returns a new [`SliceWithPos`] in unchecked mode reading from
    /// `backend`, positioned at its start.
    ///
    /// # Safety
    ///
    /// The code reading from the backend, and from the backends [created from
    /// it], performs no validation: see the [safety section] of the
    /// documentation of [`Deserialize`].
    ///
    /// [created from it]: ReadWithPos::slice_in_mode
    /// [safety section]: super::Deserialize#safety
    /// [`Deserialize`]: super::Deserialize
    pub const unsafe fn new_unchecked(backend: &'a [u8]) -> Self {
        Self::in_mode(backend)
    }
}

impl<'a, M: Mode> SliceWithPos<'a, M> {
    /// Returns a new [`SliceWithPos`] in the mode `M` reading from `backend`,
    /// positioned at its start.
    ///
    /// This function must remain private to the crate, as it creates backends
    /// in unchecked mode without any promise: who invokes it must have
    /// received one, or must create a backend in checked mode.
    pub(crate) const fn in_mode(backend: &'a [u8]) -> Self {
        Self {
            data: backend,
            pos: 0,
            _mode: PhantomData,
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
        // We do not use ok_or, as the error would be built and dropped at each
        // call, and dropping it may be a function call
        let Some(data) = self.data.get(bytes..) else {
            return Err(Error::ReadError);
        };
        self.data = data;
        self.pos += bytes;
        Ok(())
    }
}

impl<M: Mode> ReadNoStd for SliceWithPos<'_, M> {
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

impl<M: Mode> sealed::SealedBackend for SliceWithPos<'_, M> {}

impl<M: Mode> ReadWithPos for SliceWithPos<'_, M> {
    type Mode = M;

    fn pos(&self) -> usize {
        self.pos
    }

    #[inline(always)]
    fn slice_in_mode<'b>(&self, data: &'b [u8]) -> SliceWithPos<'b, M> {
        SliceWithPos::in_mode(data)
    }

    #[inline(always)]
    fn reader_in_mode<'b, F: ReadNoStd>(&self, reader: &'b mut F) -> ReaderWithPos<'b, F, M> {
        ReaderWithPos::in_mode(reader, None)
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
