/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the implementations of `Checked` and `CheckedZeroCopy` for
//! types marked with `#[epserde(checked)]`.

use super::EpserdeContext;
use quote::quote;
use std::collections::HashSet;
use syn::Data;

/// Generates the implementation of `Checked` (and, for zero-copy types,
/// `CheckedZeroCopy`) for a type marked with `#[epserde(checked)]`.
///
/// A zero-copy type is required to implement the `FromBytes` and `IntoBytes`
/// traits of zerocopy, which certify that every bit pattern is valid and that
/// there is no padding. A deep-copy type is required to have field types
/// implementing `Checked`: its derived (de)serialization code reads fields
/// in order and validates enum tags, so it is sound on arbitrary input if the
/// code of its fields is.
///
/// For non-generic types the bounds are trivial, so a type whose fields are
/// not checked is reported as an error at the derive site.
pub(crate) fn gen_checked_impl(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    let name = &ctx.derive_input.ident;
    let generics_for_impl = &ctx.generics_for_impl;
    let generics_for_type = &ctx.generics_for_type;

    if ctx.is_zero_copy {
        return quote! {
            #[automatically_derived]
            unsafe impl #generics_for_impl ::epserde::checked::Checked for #name #generics_for_type
            where
                Self: ::epserde::checked::zerocopy::FromBytes + ::epserde::checked::zerocopy::IntoBytes,
            {}

            #[automatically_derived]
            unsafe impl #generics_for_impl ::epserde::checked::CheckedZeroCopy for #name #generics_for_type
            where
                Self: ::epserde::checked::zerocopy::FromBytes + ::epserde::checked::zerocopy::IntoBytes,
            {}
        };
    }

    // Collect the field types, without duplicates, in order of appearance
    let fields: Vec<&syn::Field> = match &ctx.derive_input.data {
        Data::Struct(s) => s.fields.iter().collect(),
        Data::Enum(e) => e.variants.iter().flat_map(|v| v.fields.iter()).collect(),
        Data::Union(_) => Vec::new(),
    };
    let mut seen = HashSet::new();
    let field_types: Vec<&syn::Type> = fields
        .into_iter()
        .map(|f| &f.ty)
        .filter(|ty| seen.insert(quote!(#ty).to_string()))
        .collect();

    quote! {
        #[automatically_derived]
        unsafe impl #generics_for_impl ::epserde::checked::Checked for #name #generics_for_type
        where
            #(#field_types: ::epserde::checked::Checked,)*
        {}
    }
}
