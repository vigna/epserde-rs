/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the implementations of `Checked` and `CheckedZeroCopy`.

use super::EpserdeContext;
use quote::{quote, quote_spanned};
use std::collections::HashSet;
use syn::{Data, spanned::Spanned};

/// Generates the implementation of `Checked` (and, for zero-copy structures,
/// `CheckedZeroCopy`).
///
/// The implementations are emitted for every type except zero-copy enums,
/// whose tags have invalid bit patterns, and apply when the types of the
/// fields implement `Checked` (deep-copy types) or `CheckedZeroCopy`
/// (zero-copy structures). Deep-copy types are sound on arbitrary input in
/// checked mode if the code of their fields is, as the derived code reads
/// fields in order and validates enum tags. For zero-copy structures, the
/// constant `Checked::NO_PADDING` asserts that the size of the structure is the
/// sum of the sizes of its fields: since zero-copy types are repr(C), this
/// happens if and only if there is no padding, which is necessary only for
/// serialization. The constant chains those of the fields, so evaluating the
/// constant of the top-level type (as the checked serialization methods do)
/// evaluates the assertions of all types involved. The chaining goes through
/// the hidden function `epserde::checked::__verify`, whose calls are evaluated
/// only when the calling constant is, so a field type with padding is
/// reported only when the type is used with a checked serialization method.
///
/// Bounds on field types are higher-ranked bounds with a dummy lifetime, so
/// an implementation whose field bound does not hold (e.g., `Vec<bool>:
/// Checked`) simply does not apply.
///
/// If the type is marked with `#[epserde(checked)]`, the bounds are plain
/// bounds spanned at the field types, so the compiler reports at the
/// definition (pointing at the field) any field whose type, not involving
/// type parameters, is not checked. The constants of the fields are chained
/// directly, so the compiler evaluates at the definition those of field types
/// not involving type parameters, reporting their padding. For zero-copy
/// structures without parameters, a free constant asserts the absence of
/// padding at the definition; it contains only the padding assertion, so an
/// unsatisfied field bound is reported only at the field.
///
/// The output is wrapped in a macro of epserde that expands to nothing (or to
/// an error, if the type is marked with `#[epserde(checked)]`) if the feature
/// `checked` is not enabled.
pub(crate) fn gen_checked_impl(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    let input = ctx.derive_input;
    let name = &input.ident;
    let name_str = name.to_string();
    let generics_for_impl = &ctx.generics_for_impl;
    let generics_for_type = &ctx.generics_for_type;
    let assert = ctx.is_checked;

    if ctx.is_zero_copy {
        if let Data::Enum(_) = &input.data {
            if !assert {
                return quote!();
            }
            return syn::Error::new_spanned(
                name,
                format!(
                    "Enum {name_str} cannot be checked, as it is zero-copy, and its tags have invalid bit patterns; use #[epserde(deep_copy)] instead"
                ),
            )
            .to_compile_error();
        }
    }

    // All field types, in order of appearance, and without duplicates
    let all_field_types: Vec<&syn::Type> = match &input.data {
        Data::Struct(s) => s.fields.iter().map(|f| &f.ty).collect(),
        Data::Enum(e) => e
            .variants
            .iter()
            .flat_map(|v| v.fields.iter().map(|f| &f.ty))
            .collect(),
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    };
    let mut seen = HashSet::new();
    let field_types: Vec<&syn::Type> = all_field_types
        .iter()
        .copied()
        .filter(|ty| seen.insert(quote!(#ty).to_string()))
        .collect();

    // The trait paths are written in the spanned templates, so that errors
    // about unsatisfied bounds point at the field types
    let bounds: Vec<proc_macro2::TokenStream> = field_types
        .iter()
        .map(|ty| {
            let span = ty.span();
            let field_trait = if ctx.is_zero_copy {
                quote_spanned!(span=> ::epserde::checked::CheckedZeroCopy)
            } else {
                quote_spanned!(span=> ::epserde::checked::Checked)
            };
            if assert {
                quote_spanned! {span=> #ty: #field_trait }
            } else {
                quote_spanned! {span=> for<'__epserde_checked> #ty: #field_trait }
            }
        })
        .collect();

    let padding_msg = format!(
        "Structure {name_str} has padding, so it cannot be serialized by checked methods (its size is not the sum of the sizes of its fields)"
    );
    let padding_assert = |ty: proc_macro2::TokenStream| {
        quote! {
            assert!(
                ::core::mem::size_of::<#ty>()
                    == 0 #(+ ::core::mem::size_of::<#all_field_types>())*,
                #padding_msg
            );
        }
    };
    let padding_check = if ctx.is_zero_copy {
        padding_assert(quote!(Self))
    } else {
        quote!()
    };

    let zero_copy_impl = if ctx.is_zero_copy {
        quote! {
            #[automatically_derived]
            unsafe impl #generics_for_impl ::epserde::checked::CheckedZeroCopy for #name #generics_for_type
            where
                #(#bounds,)*
            {}
        }
    } else {
        quote!()
    };

    // With the attribute, the constants of the fields are referred to
    // directly, so the compiler evaluates at the definition those of field
    // types not involving parameters; without the attribute, a const function
    // defers the evaluation to that of the constant of the type
    let chain = if assert {
        quote! {
            #(
                let _ = <#field_types as ::epserde::checked::Checked>::NO_PADDING;
            )*
        }
    } else {
        quote! {
            #(
                ::epserde::checked::__verify::<#field_types>();
            )*
        }
    };

    // Own padding of zero-copy structures without parameters, at the
    // definition (the rest is reported by the bounds and by the direct
    // chaining of the constants of the fields)
    let early_check = if assert && ctx.is_zero_copy && input.generics.params.is_empty() {
        let check = padding_assert(quote!(#name));
        quote! {
            const _: () = { #check };
        }
    } else {
        quote!()
    };

    let items = quote! {
        #[automatically_derived]
        unsafe impl #generics_for_impl ::epserde::checked::Checked for #name #generics_for_type
        where
            #(#bounds,)*
        {
            const NO_PADDING: () = {
                #chain
                #padding_check
            };
        }

        #zero_copy_impl

        #early_check
    };

    if assert {
        quote! { ::epserde::__checked_assert! { #items } }
    } else {
        quote! { ::epserde::__checked_impls! { #items } }
    }
}
