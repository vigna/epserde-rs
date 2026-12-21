/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! [`TypeInfo`] derive code for enum types.
//!
//! [`TypeInfo`]: derive@crate::TypeInfo

use quote::quote;

use super::{TypeInfoContext, gen_type_info_traits};
use crate::utils::get_field_name;

/// Replaces every Self identifier token in the given token stream with the
/// given name, recursing into groups.
///
/// Used when copying enum discriminant expressions into the fieldless mirror
/// enum of the zero-copy type-hash path: inside the mirror, Self would denote
/// the mirror itself, which has none of the enum's impls, whereas the
/// expression was written with Self denoting the derived enum. A discriminant
/// expression mentioning Self compiles only for non-generic enums, where the
/// bare name denotes the same type.
///
/// The substitution is syntactic, so it changes the value of an expression
/// passing Self as a token to a macro (e.g., `stringify!(Self).len()`). The
/// type hash is still deterministic, and it cannot be changed without making
/// existing data unreadable, but the validation of tags needs the exact values,
/// so it does not use this function.
fn replace_self(tokens: proc_macro2::TokenStream, name: &syn::Ident) -> proc_macro2::TokenStream {
    tokens
        .into_iter()
        .map(|token| match token {
            proc_macro2::TokenTree::Ident(ident) if ident == "Self" => {
                let mut name = name.clone();
                name.set_span(ident.span());
                proc_macro2::TokenTree::Ident(name)
            }
            proc_macro2::TokenTree::Group(group) => {
                let mut replaced =
                    proc_macro2::Group::new(group.delimiter(), replace_self(group.stream(), name));
                replaced.set_span(group.span());
                proc_macro2::TokenTree::Group(replaced)
            }
            token => token,
        })
        .collect()
}

/// Returns the primitive integer type in the given repr hints, if any.
pub(crate) fn int_repr(repr_hints: &[String]) -> Option<syn::Ident> {
    repr_hints
        .iter()
        .find(|hint| {
            matches!(
                hint.as_str(),
                "u8" | "u16"
                    | "u32"
                    | "u64"
                    | "u128"
                    | "usize"
                    | "i8"
                    | "i16"
                    | "i32"
                    | "i64"
                    | "i128"
                    | "isize"
            )
        })
        .map(|hint| syn::Ident::new(hint, proc_macro2::Span::call_site()))
}

/// Generates a local fieldless enum named `mirror` with the representation and
/// the discriminants of the tag of the zero-copy enum `e`.
///
/// The fieldless enum has the same discriminants of the original enum, as
/// fields never affect discriminant values, and, by RFC 2195, it is laid out as
/// the tag of the original enum, so its values are exactly the valid tags. It
/// is used to hash the discriminant values and to validate tags.
///
/// The mirror needs the repr that fixes the discriminant values. A primitive
/// integer repr sets both the discriminant type and its wrapping, so when one
/// is present it alone is mirrored: pairing it with C (as the original
/// data-carrying enum may, e.g., repr(C, u8)) is a conflicting-repr error on a
/// fieldless enum, where C would independently pick the discriminant type.
/// Otherwise C is mirrored, giving C-int-sized discriminants. align/packed
/// govern layout, not discriminant values, and are dropped.
///
/// Each explicit discriminant expression is replaced by the result of
/// `discriminant` on the index of the variant and on the expression. Rust
/// forbids enum discriminants from mentioning the enum's generic parameters, so
/// the expressions are safe to copy into this non-generic mirror. Self,
/// however, is permitted, and inside the mirror it would denote the mirror
/// itself, so `discriminant` must return an expression not containing it. A
/// layout query such as `size_of::<Self>()` cannot occur at all: it is rejected
/// upstream as a query cycle.
pub(crate) fn gen_tag_mirror(
    repr_hints: &[String],
    e: &syn::DataEnum,
    mirror: &syn::Ident,
    discriminant: impl Fn(usize, &syn::Expr) -> proc_macro2::TokenStream,
) -> proc_macro2::TokenStream {
    let repr = match int_repr(repr_hints) {
        Some(int) => quote! { #int },
        None => quote! { C },
    };
    let variants = e.variants.iter().enumerate().map(|(i, variant)| {
        let ident = &variant.ident;
        match &variant.discriminant {
            Some((_, expr)) => {
                let expr = discriminant(i, expr);
                quote! { #ident = #expr }
            }
            None => quote! { #ident },
        }
    });
    quote! {
        #[repr(#repr)]
        #[allow(dead_code, non_camel_case_types, clippy::enum_variant_names)]
        enum #mirror {
            #(#variants,)*
        }
    }
}

/// [`TypeInfo`] derive code for enum types.
///
/// [`TypeInfo`]: derive@crate::TypeInfo
pub(crate) fn gen_enum_type_info_impl(
    ctx: TypeInfoContext,
    e: &syn::DataEnum,
) -> proc_macro2::TokenStream {
    let mut all_type_hashes = vec![];
    let mut all_align_hashes = vec![];
    let mut all_field_types = vec![];

    // A zero-copy enum is (de)serialized as raw memory, so its discriminant
    // values are part of the encoding and re-numbering variants must change the
    // type hash. We therefore hash the resolved discriminant of every variant,
    // so that layout-identical enums such as { A, B } and { A = 0, B = 1 } have
    // the same hash, and a named constant contributes its value, not its name.
    //
    // As an enum with fields cannot be cast to an integer, we cast the variants
    // of a fieldless mirror enum with the same discriminants (see
    // gen_tag_mirror), which are thus all computed by the compiler.
    //
    // Deep-copy enums write a positional tag rather than the discriminant, so
    // their discriminant values are irrelevant and are not hashed.
    let mirror_ident = syn::Ident::new("__Epserde__DiscrMirror", proc_macro2::Span::call_site());
    // The mirror is a local item in the type_hash body; it is emitted only for
    // zero-copy enums, where a repr is guaranteed to be present.
    let mirror_decl = ctx.is_zero_copy.then(|| {
        gen_tag_mirror(&ctx.repr_attrs, e, &mirror_ident, |_, expr| {
            replace_self(quote! { #expr }, ctx.name)
        })
    });

    // Process each variant
    for variant in &e.variants {
        let ident = &variant.ident;
        let mut type_hash =
            quote! { ::epserde::traits::hash_str(hasher, ::core::stringify!(#ident)); };
        if ctx.is_zero_copy {
            type_hash.extend([quote! {
                ::core::hash::Hasher::write(hasher, &(#mirror_ident::#ident as i128).to_ne_bytes());
            }]);
        }
        let mut align_hash = quote! {};

        for (field_idx, field) in variant.fields.iter().enumerate() {
            // The name of a field is hashed as a string, which for an unnamed
            // field is its index
            let field_name = get_field_name(field, field_idx);
            let hashed_type = ctx.hashed_type(&field.ty);
            type_hash.extend(quote! {
                ::epserde::traits::hash_str(hasher, ::core::stringify!(#field_name));
                <#hashed_type as TypeHash>::type_hash(hasher);
            });
            align_hash.extend(ctx.gen_field_align_hash(&field.ty));
            all_field_types.push(&field.ty);
        }

        all_type_hashes.push(type_hash);
        all_align_hashes.push(align_hash);
    }

    // Prepend the fieldless mirror enum so the per-variant casts above can name
    // it (local items are visible throughout the enclosing block).
    if let Some(mirror_decl) = mirror_decl {
        all_type_hashes.insert(0, mirror_decl);
    }

    gen_type_info_traits(ctx, &all_field_types, &all_type_hashes, &all_align_hashes)
}
