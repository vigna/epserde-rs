/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Implementations for boxed slices.

use crate::deser::helpers::*;
use crate::prelude::*;
use crate::traits::*;
use deser::*;
use ser::*;

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;

impl<T: TypeHash> TypeHash for Box<[T]> {
    fn type_hash(hasher: &mut impl core::hash::Hasher) {
        hash_str(hasher, "Box<[]>");
        T::type_hash(hasher);
    }
}

impl<T: AlignHash> AlignHash for Box<[T]> {
    fn align_hash(hasher: &mut impl core::hash::Hasher, _offset_of: &mut usize) {
        T::align_hash(hasher, &mut 0);
    }
}

super::vec::impl_seq!(Box<[T]>, Box<[DeserType<'a, T>]>);
