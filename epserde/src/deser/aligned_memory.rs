/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Heap-allocated memory with an alignment chosen at runtime.

use super::{Error, ReadNoStd};
#[cfg(not(feature = "std"))]
use alloc::alloc::{alloc, alloc_zeroed, dealloc};
use core::{alloc::Layout, ptr::NonNull};
#[cfg(feature = "std")]
use std::alloc::{alloc, alloc_zeroed, dealloc};

/// An immutable, initialized region of heap-allocated memory with an alignment
/// chosen at runtime.
///
/// The memory is accessed through a raw pointer, so an instance can be stored (and
/// moved) together with references pointing inside the memory: moving a boxed
/// slice asserts unique access to its content, which conflicts with those
/// references under the stricter aliasing models checked by Miri.
#[derive(Debug)]
pub(crate) struct AlignedMemory {
    /// The start of the memory, allocated by the global allocator with layout
    /// `layout`. All bytes are initialized.
    start: NonNull<u8>,
    /// The layout of the memory, whose size is not zero.
    layout: Layout,
}

// SAFETY: an instance owns its memory, which is made of plain bytes
unsafe impl Send for AlignedMemory {}
// SAFETY: the memory is never modified after the creation of the instance
unsafe impl Sync for AlignedMemory {}

impl AlignedMemory {
    /// Reads `size` bytes from a reader into newly allocated memory, aligned to
    /// `align`, with a single call to [`ReadNoStd::read_exact`].
    ///
    /// The length of the memory is `size`, or one if `size` is zero.
    ///
    /// In checked mode the memory passed to the reader is zeroed, as safe code
    /// cannot pass uninitialized memory to it. Zeroed memory is requested from
    /// the allocator, as large allocations are usually made of pages that have
    /// been already zeroed by the operating system, and that are not resident
    /// until they are accessed.
    ///
    /// # Safety
    ///
    /// If `CHECKED` is false, [`ReadNoStd::read_exact`] must not read the buffer it
    /// receives, which is uninitialized, and must fill it entirely when it
    /// returns without errors.
    pub(crate) unsafe fn read<const CHECKED: bool>(
        read: &mut impl ReadNoStd,
        size: usize,
        align: usize,
    ) -> anyhow::Result<Self> {
        // An allocation cannot be empty
        let layout =
            Layout::from_size_align(size.max(1), align).map_err(|_| Error::CapacityOverflow)?;
        // If size is zero the reader does not initialize the only byte
        // SAFETY: the size of the layout is not zero
        let start = unsafe {
            if CHECKED || size == 0 {
                alloc_zeroed(layout)
            } else {
                alloc(layout)
            }
        };
        let start = NonNull::new(start).ok_or(Error::CapacityOverflow)?;
        // From now on the memory is freed also in case of error or panic
        let memory = Self { start, layout };
        // SAFETY: the memory contains at least size bytes. In checked mode they
        // are initialized; in unchecked mode the caller guarantees that
        // read_exact does not read them, and that it fills them, so when the
        // instance is returned all bytes are initialized.
        unsafe { read.read_exact(core::slice::from_raw_parts_mut(start.as_ptr(), size))? };
        Ok(memory)
    }

    /// Returns the bytes of the memory.
    pub(crate) fn as_bytes(&self) -> &[u8] {
        // SAFETY: the memory contains layout.size() initialized bytes, which are
        // never modified after the creation of the instance
        unsafe { core::slice::from_raw_parts(self.start.as_ptr(), self.layout.size()) }
    }
}

impl Drop for AlignedMemory {
    fn drop(&mut self) {
        // SAFETY: the memory has been allocated by the global allocator with
        // this layout
        unsafe { dealloc(self.start.as_ptr(), self.layout) }
    }
}

#[cfg(feature = "mem_dbg")]
mod mem_dbg_impls {
    use super::AlignedMemory;
    use mem_dbg::{False, FlatType, HashMap, MemDbgImpl, MemSize, SizeFlags};

    impl FlatType for AlignedMemory {
        type Flat = False;
    }

    impl MemSize for AlignedMemory {
        fn mem_size_rec(&self, _flags: SizeFlags, _refs: &mut HashMap<usize, usize>) -> usize {
            size_of::<Self>() + self.layout.size()
        }
    }

    impl MemDbgImpl for AlignedMemory {}
}
