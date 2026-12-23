/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the validation of the bit patterns of zero-copy types, that
//! is, of the items `ANY_BITS` and `is_valid_bits` of `ZeroCopy`, and
//! of the layout of zero-copy enums.
//!
//! Zero-copy enums are `repr(C)`, possibly with an integer type for the tag:
//! by RFC 2195, such an enum is laid out as a `repr(C)` structure containing
//! the tag, followed by a `repr(C)` union of `repr(C)` structures containing
//! the fields of each variant. The tag is a fieldless enum with the same
//! discriminants, which is `repr(C)`, or has the given integer type. Thus, we
//! generate a local fieldless enum mirroring the tag (the same used by the
//! type hash), whose values give the valid tags, and we compute the offsets of
//! the fields of each variant using the `repr(C)` layout algorithm (each field
//! is placed at the first offset after the previous field that is a multiple of
//! its alignment).

use super::EpserdeContext;
use super::helpers::gen_field_match;
use crate::attrs::repr_hints;
use crate::type_info::enums::{gen_tag_mirror, int_repr};
use crate::utils::mentions_self;
use quote::{format_ident, quote};
use syn::{Data, DataEnum};

/// Returns the name of the fieldless enum mirroring the tag of a zero-copy
/// enum.
pub(crate) fn tag_name() -> syn::Ident {
    format_ident!("__Epserde__Tag")
}

/// Generates the definition of a local fieldless enum with the
/// representation and the discriminants of the tag of the given enum (see
/// [`gen_tag_mirror`]), and of a constant `__EPSERDE__TAGS` containing its
/// values in order of declaration.
///
/// The discriminant expressions mentioning `Self`, which in the definition of
/// the tag would denote the tag itself, are evaluated in the implementation for
/// the enum of a local trait, where `Self` has its original meaning also when
/// it is in the input of a macro or in a nested item.
///
/// Rust does not permit the discriminants of an enum with parameters to depend
/// on `Self`, so in this case the token can appear only where it does not
/// denote the enum (e.g., in `stringify!(Self)`), and the expressions are
/// copied verbatim.
pub(crate) fn gen_tag_def(ctx: &EpserdeContext, e: &DataEnum) -> proc_macro2::TokenStream {
    let tag = tag_name();
    // Zero-copy types are checked to be repr(C) before we get here, so the
    // hints parse
    let hints = repr_hints(&ctx.derive_input.attrs).unwrap_or_default();
    let name = &ctx.derive_input.ident;
    let discr_name = |i: usize| format_ident!("__EPSERDE__DISCR__{i}");
    let depends_on_self =
        |expr: &syn::Expr| ctx.type_const_params.is_empty() && mentions_self(quote!(#expr));
    let mirror = gen_tag_mirror(&hints, e, &tag, |i, expr| {
        if depends_on_self(expr) {
            let discr = discr_name(i);
            quote!(<#name as __Epserde__Discr>::#discr)
        } else {
            quote!(#expr)
        }
    });
    // The type of the discriminants
    let int = int_repr(&hints).unwrap_or_else(|| format_ident!("isize"));
    let (discrs, exprs): (Vec<_>, Vec<_>) = e
        .variants
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.discriminant.as_ref().map(|(_, expr)| (i, expr)))
        .filter(|(_, expr)| depends_on_self(expr))
        .map(|(i, expr)| (discr_name(i), expr))
        .unzip();
    let discr_def = (!discrs.is_empty()).then(|| {
        quote! {
            trait __Epserde__Discr {
                #(const #discrs: #int;)*
            }
            impl __Epserde__Discr for #name {
                #(const #discrs: #int = #exprs;)*
            }
        }
    });
    let idents = e.variants.iter().map(|v| &v.ident);
    let num_variants = e.variants.len();
    quote! {
        #discr_def
        #mirror
        const __EPSERDE__TAGS: [#tag; #num_variants] = [#(#tag::#idents,)*];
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
            // Shadowing instead of mutation, which would trigger an unused_mut
            // warning on enums without fields
            let align = 1_usize;
            #(
                let align = if align < ::core::mem::align_of::<#tys>() {
                    ::core::mem::align_of::<#tys>()
                } else {
                    align
                };
            )*
            align
        }
    }
}

/// Returns the names of the given fields, which are the indices for unnamed
/// fields.
pub(crate) fn field_names(fields: &syn::Fields) -> Vec<proc_macro2::TokenStream> {
    fields
        .iter()
        .enumerate()
        .map(|(i, f)| match &f.ident {
            Some(ident) => quote!(#ident),
            None => {
                let index = syn::Index::from(i);
                quote!(#index)
            }
        })
        .collect()
}

/// Generates the check that the fields of a zero-copy type, and their types,
/// are those of the declaration received by the derive macro.
///
/// An attribute macro following the derive macro is applied afterwards, so it
/// might add a field, or change the type of a field, and the generated
/// implementation of `ZeroCopy` would not be correct for the resulting type.
///
/// The value is matched by value, and not by reference, as a reference to a
/// field of a packed structure might not be aligned. A raw pointer is not
/// coerced to a pointer to another sized type, so the comparison is exact.
fn gen_fields_check(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    gen_field_match(
        ctx,
        &quote!(Self),
        |ty, binding| quote!(let _: *const #ty = ::core::ptr::addr_of!(#binding);),
    )
}

/// Generates the items `ANY_BITS` and `is_valid_bits` of `ZeroCopy`
/// for a zero-copy type.
///
/// The definition of `ANY_BITS` contains the check of the fields (see
/// [`gen_fields_check`]).
///
/// For structures, the bytes of each field, located with `offset_of!`, must
/// be valid for the type of the field. For enums, the tag must be one of the
/// valid tags, and the bytes of each field of the corresponding variant must
/// be valid for its type.
///
/// The methods of iterators must be called with a fully qualified path, as the
/// generated code is in the scope of the user: a method with the same name that
/// takes the receiver by value, provided by a trait in scope, would have the
/// precedence, and invalid values would be accepted.
pub(crate) fn gen_valid_bits_items(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    let fields_check = gen_fields_check(ctx);
    match &ctx.derive_input.data {
        Data::Struct(s) => {
            let tys: Vec<&syn::Type> = s.fields.iter().map(|f| &f.ty).collect();
            let names = field_names(&s.fields);
            quote! {
                const ANY_BITS: bool = {
                    #fields_check
                    true #(&& <#tys as ::epserde::traits::ZeroCopy>::ANY_BITS)*
                };

                #[inline(always)]
                fn is_valid_bits(bytes: &[u8]) -> bool {
                    let size = ::core::mem::size_of::<Self>();
                    // Values of zero-sized zero-copy types are always valid
                    size == 0 || ::core::iter::Iterator::all(&mut <[u8]>::chunks_exact(bytes, size), |bytes| {
                        true #(&& {
                            let offset = ::core::mem::offset_of!(Self, #names);
                            <#tys as ::epserde::traits::ZeroCopy>::is_valid_bits(
                                &bytes[offset..offset + ::core::mem::size_of::<#tys>()],
                            )
                        })*
                    })
                }
            }
        }
        // Zero-copy enums are repr(C), and enums without variants cannot be
        // repr(C) (E0084), so there is at least one variant
        Data::Enum(e) => {
            let tag = tag_name();
            let union_align = gen_union_align(e);
            let arms = e.variants.iter().enumerate().map(|(i, v)| {
                let tys = v.fields.iter().map(|f| &f.ty);
                quote! {
                    #i => {
                        #[allow(unused_mut)]
                        let mut offset = payload;
                        #(
                            offset = offset.next_multiple_of(::core::mem::align_of::<#tys>());
                            if !<#tys as ::epserde::traits::ZeroCopy>::is_valid_bits(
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
                const ANY_BITS: bool = {
                    #fields_check
                    false
                };

                fn is_valid_bits(bytes: &[u8]) -> bool {
                    let tag_size = ::core::mem::size_of::<#tag>();
                    // Validates a single value
                    let valid = |bytes: &[u8]| -> bool {
                        let tag_bytes = &bytes[..tag_size];
                        let ::core::option::Option::Some(variant) = ::core::iter::Iterator::position(&mut <[_]>::iter(&__EPSERDE__TAGS), |t| {
                            // SAFETY: a fieldless enum has no padding, so all
                            // its bytes are initialized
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
                    };
                    // A zero-copy enum has a tag, so it is not zero-sized
                    ::core::iter::Iterator::all(
                        &mut <[u8]>::chunks_exact(bytes, ::core::mem::size_of::<Self>()),
                        valid,
                    )
                }
            }
        }
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    }
}
