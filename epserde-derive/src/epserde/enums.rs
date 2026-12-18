/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! [`Epserde`] derive code for enum types.
//!
//! [`Epserde`]: derive@crate::Epserde

use quote::{format_ident, quote};

use super::EpserdeContext;
use super::classify::FieldClassification;
use super::helpers::{
    gen_deep_copy_impl, gen_eps_deser_method_call, gen_epserde_parts, gen_zero_copy_impl,
};
use crate::attrs::is_force_full_copy;
use crate::utils::get_field_name;

/// [`Epserde`] derive code for enum types.
///
/// [`Epserde`]: derive@crate::Epserde
pub(crate) fn gen_epserde_enum_impl(
    ctx: &EpserdeContext,
    e: &syn::DataEnum,
) -> proc_macro2::TokenStream {
    let mut variant_ids = vec![];
    // For each variant, a match arm, the serialization code, and the full-copy
    // and ε-copy deserialization code
    let mut variant_arm = vec![];
    let mut variant_ser = vec![];
    let mut variant_full_des = vec![];
    let mut variant_eps_des = vec![];
    // All field types for all variants
    let mut all_fields_types = vec![];
    // Whether each entry in all_fields_types is full-copy.
    let mut all_full_deser_fields = vec![];
    let mut cls = FieldClassification::default();

    for (variant_id, variant) in e.variants.iter().enumerate() {
        let ident = &variant.ident;
        variant_ids.push(ident);

        let field_types: Vec<_> = variant.fields.iter().map(|f| &f.ty).collect();
        let mut field_names = vec![];
        let mut field_labels = vec![];
        let mut field_bindings = vec![];
        let mut method_calls = vec![];

        for (field_idx, field) in variant.fields.iter().enumerate() {
            // This syntax works also for unnamed fields, using their index
            let field_name = get_field_name(field, field_idx);
            let deser_full = cls.classify_field(
                ctx,
                &format_args!("{ident}::{field_name}"),
                &field.ty,
                is_force_full_copy(field),
            );
            method_calls.push(gen_eps_deser_method_call(
                &field_name,
                &field.ty,
                deser_full,
            ));
            all_full_deser_fields.push(deser_full);

            // Unnamed fields are serialized with names of the form v0, v1, ...
            field_labels.push(match &field.ident {
                Some(name) => name.to_string(),
                None => format!("v{field_idx}"),
            });
            // Fields are bound to reserved identifiers so that a field named,
            // e.g., backend cannot shadow the writer parameter of _ser_inner.
            // The identifiers have the hygiene of the macro, so that lints on
            // names do not apply to them.
            field_bindings.push(format_ident!(
                "__epserde__field__{field_idx}",
                span = proc_macro2::Span::mixed_site()
            ));
            field_names.push(field_name);
        }

        variant_arm.push(quote! { #ident{ #( #field_names: #field_bindings, )* } });
        variant_ser.push(quote! {
            unsafe { WriteWithNames::write(backend, "tag", &#variant_id)? };
            #(
                unsafe { WriteWithNames::write(backend, #field_labels, #field_bindings)? };
            )*
        });
        variant_full_des.push(quote! {
            #(
                #field_names: unsafe { <#field_types as DeserFullInner>::_deser_full_inner(backend)? },
            )*
        });
        variant_eps_des.push(quote! { #( #method_calls, )* });
        all_fields_types.extend(field_types);
    }

    let mut parts = gen_epserde_parts(ctx, &cls, &all_fields_types, &all_full_deser_fields);
    if ctx.attrs.is_zero_copy {
        return gen_zero_copy_impl(ctx, &parts);
    }

    let tag = 0..variant_arm.len();
    let ser_body = if variant_arm.is_empty() {
        // An enum without variants cannot be zero-copy, as Rust does not allow
        // repr(C) on it, so the hint to declare it as such does not apply
        parts.could_be_zero_copy = quote!(false);
        // An enum without variants has no values: dereferencing self makes the
        // empty match exhaustive, and the match has type !, so it is the whole
        // body
        quote! { match *self {} }
    } else {
        quote! {
            match self {
                #(
                   Self::#variant_arm => { #variant_ser }
                )*
            }
            Ok(())
        }
    };
    let gen_deser_body = |ty: proc_macro2::TokenStream, fields: &[proc_macro2::TokenStream]| {
        let tag = tag.clone();
        quote! {
            match unsafe { <usize as DeserFullInner>::_deser_full_inner(backend)? } {
                #(
                    #tag => Ok(#ty::#variant_ids{ #fields }),
                )*
                tag => Err(::epserde::deser::Error::InvalidTag(tag)),
            }
        }
    };
    let full_body = gen_deser_body(quote!(Self), &variant_full_des);
    let eps_body = gen_deser_body(quote!(Self::DeserType::<'_>), &variant_eps_des);
    gen_deep_copy_impl(
        ctx,
        &parts,
        "Enum",
        &all_fields_types,
        ser_body,
        full_body,
        eps_body,
    )
}
