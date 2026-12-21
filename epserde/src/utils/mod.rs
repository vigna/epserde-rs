/*
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Utility structures for (de)serialization: an [`AlignedCursor`] is an
//! in-memory backend aligned to an [`AlignmentBlock`].

mod aligned_cursor;
pub use aligned_cursor::{AlignedCursor, AlignmentBlock};
