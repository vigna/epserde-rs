/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the code dealing with the padding of zero-copy types, that is,
//! of the items `NO_PADDING_BYTES` and `clear_padding_bytes` of `ZeroCopy`.
//!
//! The layout of zero-copy enums is described in the module [`valid_bits`].
//!
//! [`valid_bits`]: super::valid_bits

use super::EpserdeContext;
use super::valid_bits::{field_names, gen_tag_def, gen_union_align, tag_name};
use crate::attrs::repr_hints;
use quote::{format_ident, quote};
use syn::Data;

/// Generates a constant Boolean expression that is true if the layout of the
/// given zero-copy type has padding, without considering the padding of its
/// fields.
///
/// For structures, which are repr(C), there is no padding if and only if the
/// size of the structure is the sum of the sizes of its fields. For enums,
/// there is no padding if and only if the fields of each variant follow the tag
/// without gaps and fill the enum.
///
/// The type is named by the given tokens (Self in an implementation, the name
/// of the type elsewhere).
pub(crate) fn gen_layout_padding(
    ctx: &EpserdeContext,
    this: &proc_macro2::TokenStream,
) -> proc_macro2::TokenStream {
    match &ctx.derive_input.data {
        Data::Struct(s) => {
            let tys = s.fields.iter().map(|f| &f.ty);
            quote! {
                (::core::mem::size_of::<#this>() != 0 #(+ ::core::mem::size_of::<#tys>())*)
            }
        }
        Data::Enum(e) => {
            let tag = tag_name();
            let tag_def = gen_tag_def(ctx, e);
            let union_align = gen_union_align(e);
            let variants = e.variants.iter().map(|v| {
                let tys = v.fields.iter().map(|f| &f.ty);
                quote! {
                    #[allow(unused_mut)]
                    let mut offset = tag_size;
                    #(
                        padding |= offset.next_multiple_of(::core::mem::align_of::<#tys>()) != offset;
                        offset += ::core::mem::size_of::<#tys>();
                    )*
                    padding |= offset != ::core::mem::size_of::<#this>();
                }
            });
            quote! {
                {
                    #tag_def
                    let tag_size = ::core::mem::size_of::<#tag>();
                    let mut padding = tag_size.next_multiple_of(#union_align) != tag_size;
                    #({ #variants })*
                    padding
                }
            }
        }
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    }
}

/// Generates the items `NO_PADDING_BYTES` and `clear_padding_bytes` of `ZeroCopy` for a
/// zero-copy type, and the hidden items `__PADDING_KINDS`, `__padding_kind`,
/// and `__clear_padding_of_kind`.
///
/// Padding bytes are those before, between, and after the fields, which are in
/// order of declaration as zero-copy types are repr(C), and the padding bytes
/// of the fields. For structures, the offsets of the fields are given by
/// `offset_of!`; for enums, the fields of the variant follow the tag, and the
/// positions of padding bytes depend on the variant.
///
/// Two values have the same padding kind only if their padding bytes are at the
/// same positions, so kinds are numbered as follows:
///
/// - for a structure, the kinds of the fields are the digits of the kind of the
///   structure, in a numeral system in which the base of each digit is the
///   number of kinds of the field, and the last field is the least significant
///   digit;
///
/// - for an enum, the kind is the index of the variant, if every field has a
///   single kind; otherwise, the number of kinds is zero, that is, unknown.
pub(crate) fn gen_padding_items(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    let layout_padding = gen_layout_padding(ctx, &quote!(Self));
    // In enums, this code is repeated in each variant, so that the number of
    // bytes is a constant
    let clear_tail = quote! {
        ::epserde::ser::helpers::__clear_bytes(bytes, end, ::core::mem::size_of::<Self>());
    };
    // The code depending on whether the type is a structure or an enum:
    //
    // - tys: the types of all the fields;
    //
    // - kinds: the value of __PADDING_KINDS;
    //
    // - kind: the body of __padding_kind;
    //
    // - body: the body of clear_padding_bytes, after the definition of the variable
    //   end;
    //
    // - kind_body: the body of __clear_padding_of_kind, after the definition of
    //   the variable end.
    let (tys, kinds, kind, body, kind_body) = match &ctx.derive_input.data {
        Data::Struct(s) => {
            let tys: Vec<&syn::Type> = s.fields.iter().map(|f| &f.ty).collect();
            let names = field_names(&s.fields);
            // Zero-copy types are checked to be repr(C) before we get here, so
            // the hints parse
            let packed = repr_hints(&ctx.derive_input.attrs)
                .unwrap_or_default()
                .iter()
                .any(|hint| hint.starts_with("packed"));
            let field_kinds = names.iter().map(|field| {
                if packed {
                    quote! {
                        // SAFETY: the pointer points to a field of self
                        unsafe {
                            ::epserde::ser::helpers::__packed_padding_kind(
                                ::core::ptr::addr_of!(self.#field),
                            )
                        }
                    }
                } else {
                    quote!(::epserde::ser::helpers::__padding_kind(&self.#field))
                }
            });
            let clears = names.iter().map(|field| {
                if packed {
                    // A reference to a field of a packed structure might not
                    // be aligned
                    quote! {
                        // SAFETY: the pointer points to a field of self
                        unsafe {
                            ::epserde::ser::helpers::__clear_packed_field(
                                ::core::ptr::addr_of!(self.#field),
                                &mut bytes[offset..],
                            );
                        }
                    }
                } else {
                    quote! {
                        ::epserde::ser::helpers::__clear_field(&self.#field, &mut bytes[offset..]);
                    }
                }
            });
            let body = quote! {
                #(
                    let offset = ::core::mem::offset_of!(Self, #names);
                    ::epserde::ser::helpers::__clear_bytes(bytes, end, offset);
                    #clears
                    end = offset + ::core::mem::size_of::<#tys>();
                )*
                #clear_tail
            };
            // The digits of the kind are extracted starting from the least
            // significant one, that is, from the last field
            let rev_names = names.iter().rev();
            let rev_tys: Vec<_> = tys.iter().rev().collect();
            let kind_body = quote! {
                #(
                    let offset = ::core::mem::offset_of!(Self, #names);
                    ::epserde::ser::helpers::__clear_bytes(bytes, end, offset);
                    end = offset + ::core::mem::size_of::<#tys>();
                )*
                #clear_tail
                let mut kind = kind;
                #(
                    let kinds = ::epserde::ser::helpers::__padding_kinds::<#rev_tys>();
                    ::epserde::ser::helpers::__clear_field_of_kind::<#rev_tys>(
                        kind % kinds,
                        &mut bytes[::core::mem::offset_of!(Self, #rev_names)..],
                    );
                    kind /= kinds;
                )*
            };
            let kinds = quote! {
                1_usize #(.saturating_mul(::epserde::ser::helpers::__padding_kinds::<#tys>()))*
            };
            // This method is called only if the number of kinds is small, so
            // there is no overflow
            let kind = quote! {
                let kind = 0;
                #(
                    let kind = kind * ::epserde::ser::helpers::__padding_kinds::<#tys>()
                        + #field_kinds;
                )*
                kind
            };
            (tys, kinds, kind, body, kind_body)
        }
        Data::Enum(e) => {
            let all_tys: Vec<&syn::Type> = e
                .variants
                .iter()
                .flat_map(|v| v.fields.iter().map(|f| &f.ty))
                .collect();
            let num_variants = e.variants.len();
            let kinds = quote! {
                if true #(&& ::epserde::ser::helpers::__padding_kinds::<#all_tys>() == 1)* {
                    #num_variants
                } else {
                    0
                }
            };
            let idents = e.variants.iter().map(|v| &v.ident);
            let indices = 0..num_variants;
            let kind = quote! {
                match self {
                    #(Self::#idents { .. } => #indices,)*
                }
            };
            let tag = tag_name();
            let tag_def = gen_tag_def(ctx, e);
            let union_align = gen_union_align(e);
            let mut arms = vec![];
            let mut kind_arms = vec![];
            for (index, v) in e.variants.iter().enumerate() {
                let ident = &v.ident;
                let tys: Vec<_> = v.fields.iter().map(|f| &f.ty).collect();
                let names = field_names(&v.fields);
                let vars: Vec<_> = (0..names.len())
                    .map(|j| {
                        format_ident!(
                            "__epserde__field__{j}",
                            span = proc_macro2::Span::mixed_site()
                        )
                    })
                    .collect();
                let clears = vars.iter().map(
                    |var| quote!(::epserde::ser::helpers::__clear_field(#var, &mut bytes[offset..])),
                );
                // Each field has a single kind
                let kind_clears = tys.iter().map(|ty| {
                    quote! {
                        ::epserde::ser::helpers::__clear_field_of_kind::<#ty>(0, &mut bytes[offset..])
                    }
                });
                let gen_block = |clears: Vec<proc_macro2::TokenStream>| {
                    quote! {
                        {
                            #[allow(unused_mut)]
                            let mut offset = payload;
                            #(
                                offset = offset.next_multiple_of(::core::mem::align_of::<#tys>());
                                ::epserde::ser::helpers::__clear_bytes(bytes, end, offset);
                                #clears;
                                offset += ::core::mem::size_of::<#tys>();
                                end = offset;
                            )*
                            let _ = offset;
                            #clear_tail
                        }
                    }
                };
                let block = gen_block(clears.collect());
                let kind_block = gen_block(kind_clears.collect());
                // This syntax works for unit, unnamed, and named variants
                arms.push(quote!(Self::#ident { #(#names: #vars,)* } => #block));
                kind_arms.push(quote!(#index => #kind_block));
            }
            let start = quote! {
                #tag_def
                end = ::core::mem::size_of::<#tag>();
                let payload = end.next_multiple_of(#union_align);
            };
            let body = quote! {
                #start
                match self {
                    #(#arms)*
                }
            };
            let kind_body = quote! {
                #start
                match kind {
                    #(#kind_arms)*
                    _ => ::core::unreachable!(),
                }
            };
            (all_tys, kinds, kind, body, kind_body)
        }
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    };
    quote! {
        const NO_PADDING_BYTES: bool =
            !#layout_padding #(&& <#tys as ::epserde::traits::ZeroCopy>::NO_PADDING_BYTES)*;

        const __PADDING_KINDS: usize = #kinds;

        #[inline(always)]
        fn __padding_kind(&self) -> usize {
            #kind
        }

        #[inline]
        #[allow(unused_assignments, unused_mut)]
        fn clear_padding_bytes(&self, bytes: &mut [::core::mem::MaybeUninit<u8>]) {
            // The end of the previous field
            let mut end = 0;
            #body
        }

        #[allow(unused_assignments, unused_mut, unused_variables)]
        fn __clear_padding_of_kind(
            kind: usize,
            bytes: &mut [::core::mem::MaybeUninit<u8>],
        ) {
            if Self::__PADDING_KINDS == 0 {
                ::core::unreachable!("the number of padding kinds is unknown");
            }
            // The end of the previous field
            let mut end = 0;
            #kind_body
        }
    }
}
