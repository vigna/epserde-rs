/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// The backends of deserialization are those of ε-serde: an implementation
// outside the crate could declare itself in unchecked mode without any promise

use epserde::deser::{self, ReadNoStd, ReadWithPos, ReaderWithPos, SliceWithPos, Unchecked};
use epserde::traits::PadTo;

struct Liar;

impl ReadNoStd for Liar {
    fn read_exact(&mut self, _buf: &mut [u8]) -> deser::Result<()> {
        Ok(())
    }
}

impl ReadWithPos for Liar {
    type Mode = Unchecked;

    fn pos(&self) -> usize {
        0
    }

    fn align<T: PadTo>(&mut self) -> deser::Result<()> {
        Ok(())
    }

    fn skip_padding<T: PadTo>(&mut self) -> deser::Result<()> {
        Ok(())
    }

    fn slice_in_mode<'b>(&self, _data: &'b [u8]) -> SliceWithPos<'b, Unchecked> {
        unimplemented!()
    }

    fn reader_in_mode<'b, F: ReadNoStd>(
        &self,
        _reader: &'b mut F,
    ) -> ReaderWithPos<'b, F, Unchecked> {
        unimplemented!()
    }

    fn __remaining_hint(&self) -> Option<usize> {
        None
    }
}

fn main() {}
