/*
 * SPDX-FileCopyrightText: 2023 Inria
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tuple-specific tests. Round trips for small homogeneous tuples of
//! zero-copy types are in test_zero.rs.

use epserde::prelude::*;

#[macro_use]
mod common;

macro_rules! test_tuple {
    ($test_name:ident, $ty:ty, $data: expr) => {
        #[test]
        fn $test_name() -> anyhow::Result<()> {
            impl_test!([*] $ty, $data);
            Ok(())
        }
    };
}

// Tuples are supported up to arity 12
test_tuple!(
    test_tuple_arity_12,
    (i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32, i32),
    (1_i32, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)
);
