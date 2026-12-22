/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations of [`SerInner`] and of the deserialization traits
//! ([`Deser`], [`DeserFullInner`], and [`DeserEpsInner`]) for standard
//! Rust types.
//!
//! The crate documentation lists the copy type and the [(de)serialization
//! types] of each standard type.
//!
//! [(de)serialization types]: crate#serialization-and-deserialization-types
//! [`SerInner`]: crate::ser::SerInner
//! [`Deser`]: crate::deser::Deser
//! [`DeserFullInner`]: crate::deser::DeserFullInner
//! [`DeserEpsInner`]: crate::deser::DeserEpsInner

pub mod array;
pub mod iter;
pub mod prim;
pub mod slice;
pub mod tuple;
pub mod wrapper;

pub mod boxed_slice;
pub mod string;
pub mod vec;

pub mod stdlib;
