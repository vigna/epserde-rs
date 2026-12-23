/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Attribute macros for the compile-fail tests in `tests/fail/attr`.

use proc_macro::TokenStream;

/// Replaces the text of the first string literal with that of the second one.
///
/// If this attribute follows a derive macro, the derive macro receives the
/// original item.
#[proc_macro_attribute]
pub fn replace(args: TokenStream, item: TokenStream) -> TokenStream {
    let args = args.to_string();
    let literals: Vec<&str> = args.split('"').collect();
    let item = item.to_string();
    assert!(item.contains(literals[1]), "{item}");
    item.replace(literals[1], literals[3]).parse().unwrap()
}
