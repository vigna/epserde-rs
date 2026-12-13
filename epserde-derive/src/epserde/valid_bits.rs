/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the validation of the bit patterns of zero-copy types, that
//! is, of the items `ANY_BITS` and `is_valid_bits` of `CopyType`, and
//! of the layout of zero-copy enums.
//!
//! Zero-copy enums are `repr(C)`, possibly with an integer type for the tag:
//! by RFC 2195, such an enum is laid out as a `repr(C)` structure containing
//! the tag, followed by a `repr(C)` union of `repr(C)` structures containing
//! the fields of each variant. The tag is a field-less enum with the same
//! discriminants, which is `repr(C)`, or has the given integer type. Thus, we
//! generate a local field-less enum mirroring the tag, whose values give the
//! valid tags, and we compute the offsets of the fields of each variant using
//! the `repr(C)` layout algorithm (each field is placed at the first offset
//! after the previous field that is a multiple of its alignment).

use super::EpserdeContext;
use crate::attrs::repr_hints;
use crate::type_info::enums::replace_self;
use quote::{format_ident, quote};
use syn::{Data, DataEnum};

/// The integer types that can specify the tag type of an enum.
const INT_REPRS: [&str; 12] = [
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
];

/// Returns the name of the field-less enum mirroring the tag of a zero-copy
/// enum.
pub(crate) fn tag_name() -> syn::Ident {
    format_ident!("__EpserdeTag")
}

/// Generates the definition of a local field-less enum with the
/// representation and the discriminants of the tag of the given enum, and of
/// a constant `__EPSERDE_TAGS` containing its values in order of declaration.
pub(crate) fn gen_tag_def(ctx: &EpserdeContext, e: &DataEnum) -> proc_macro2::TokenStream {
    let tag = tag_name();
    // Zero-copy types are checked to be repr(C) before we get here, so the
    // hints parse
    let hints = repr_hints(&ctx.derive_input.attrs).unwrap_or_default();
    let repr = match hints.iter().find(|h| INT_REPRS.contains(&h.as_str())) {
        Some(int) => {
            let int = format_ident!("{}", int);
            quote!(#int)
        }
        None => quote!(C),
    };
    let variants = e.variants.iter().map(|v| {
        let ident = &v.ident;
        match &v.discriminant {
            // Self would denote the mirror (see replace_self)
            Some((_, expr)) => {
                let expr = replace_self(quote!(#expr), &ctx.derive_input.ident);
                quote!(#ident = #expr)
            }
            None => quote!(#ident),
        }
    });
    let idents = e.variants.iter().map(|v| &v.ident);
    let num_variants = e.variants.len();
    quote! {
        #[repr(#repr)]
        #[derive(Clone, Copy)]
        #[allow(dead_code, non_camel_case_types, clippy::enum_variant_names)]
        enum #tag {
            #(#variants,)*
        }
        const __EPSERDE_TAGS: [#tag; #num_variants] = [#(#tag::#idents,)*];
    }
}

/// Generates an expression computing the alignment of the union of the
/// variants of the given enum, that is, the maximum alignment of the types
/// of its fields (one, if there are no fields).
pub(crate) fn gen_union_align(e: &DataEnum) -> proc_macro2::TokenStream {
    let tys = e
        .variants
        .iter()
        .flat_map(|v| v.fields.iter().map(|f| &f.ty));
    quote! {
        {
            let mut align = 1_usize;
            #(
                if align < ::core::mem::align_of::<#tys>() {
                    align = ::core::mem::align_of::<#tys>();
                }
            )*
            align
        }
    }
}

/// Generates the items `ANY_BITS` and `is_valid_bits` of `CopyType`
/// for a zero-copy type.
///
/// For structures, the bytes of each field, located with `offset_of!`, must
/// be valid for the type of the field. For enums, the tag must be one of the
/// valid tags, and the bytes of each field of the corresponding variant must
/// be valid for its type.
pub(crate) fn gen_valid_bits_items(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    match &ctx.derive_input.data {
        Data::Struct(s) => {
            let tys: Vec<&syn::Type> = s.fields.iter().map(|f| &f.ty).collect();
            let names: Vec<proc_macro2::TokenStream> = s
                .fields
                .iter()
                .enumerate()
                .map(|(i, f)| match &f.ident {
                    Some(ident) => quote!(#ident),
                    None => {
                        let index = syn::Index::from(i);
                        quote!(#index)
                    }
                })
                .collect();
            quote! {
                const ANY_BITS: bool =
                    true #(&& <#tys as ::epserde::traits::CopyType>::ANY_BITS)*;

                #[inline(always)]
                fn is_valid_bits(bytes: &[u8]) -> bool {
                    true #(&& {
                        let offset = ::core::mem::offset_of!(Self, #names);
                        <#tys as ::epserde::traits::CopyType>::is_valid_bits(
                            &bytes[offset..offset + ::core::mem::size_of::<#tys>()],
                        )
                    })*
                }
            }
        }
        Data::Enum(e) => {
            if e.variants.is_empty() {
                return quote! {
                    const ANY_BITS: bool = false;

                    fn is_valid_bits(_bytes: &[u8]) -> bool {
                        false
                    }
                };
            }
            let tag = tag_name();
            let tag_def = gen_tag_def(ctx, e);
            let union_align = gen_union_align(e);
            let arms = e.variants.iter().enumerate().map(|(i, v)| {
                let tys = v.fields.iter().map(|f| &f.ty);
                quote! {
                    #i => {
                        #[allow(unused_mut)]
                        let mut offset = payload;
                        #(
                            offset = offset.next_multiple_of(::core::mem::align_of::<#tys>());
                            if !<#tys as ::epserde::traits::CopyType>::is_valid_bits(
                                &bytes[offset..offset + ::core::mem::size_of::<#tys>()],
                            ) {
                                return false;
                            }
                            offset += ::core::mem::size_of::<#tys>();
                        )*
                        let _ = offset;
                        true
                    }
                }
            });
            quote! {
                const ANY_BITS: bool = false;

                fn is_valid_bits(bytes: &[u8]) -> bool {
                    #tag_def
                    let tag_size = ::core::mem::size_of::<#tag>();
                    let tag_bytes = &bytes[..tag_size];
                    let Some(variant) = __EPSERDE_TAGS.iter().position(|t| {
                        // SAFETY: a field-less enum has no padding, so all its
                        // bytes are initialized
                        let valid = unsafe {
                            ::core::slice::from_raw_parts(
                                t as *const #tag as *const u8,
                                tag_size,
                            )
                        };
                        tag_bytes == valid
                    }) else {
                        return false;
                    };
                    let payload = tag_size.next_multiple_of(#union_align);
                    match variant {
                        #(#arms)*
                        _ => false,
                    }
                }
            }
        }
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    }
}
