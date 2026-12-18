/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! [`Epserde`] derive code for struct types.
//!
//! [`Epserde`]: derive@crate::Epserde

use quote::quote;

use super::EpserdeContext;
use super::classify::FieldClassification;
use super::helpers::{
    gen_deep_copy_impl, gen_eps_deser_method_call, gen_epserde_parts, gen_zero_copy_impl,
};
use crate::attrs::is_force_full_copy;
use crate::utils::get_field_name;

/// [`Epserde`] derive code for struct types.
///
/// [`Epserde`]: derive@crate::Epserde
pub(crate) fn gen_epserde_struct_impl(
    ctx: &EpserdeContext,
    s: &syn::DataStruct,
) -> syn::Result<proc_macro2::TokenStream> {
    let mut field_names = vec![];
    let mut field_types = vec![];
    let mut method_calls = vec![];
    let mut full_deser_fields = vec![];
    let mut cls = FieldClassification::default();

    for (field_idx, field) in s.fields.iter().enumerate() {
        let field_name = get_field_name(field, field_idx);
        let field_type = &field.ty;
        let force_full_copy = is_force_full_copy(field);

        let deser_full = cls.classify_field(ctx, &field_name, field_type, force_full_copy);

        method_calls.push(gen_eps_deser_method_call(
            &field_name,
            field_type,
            deser_full,
        ));

        field_names.push(field_name);
        field_types.push(field_type);
        full_deser_fields.push(deser_full);
    }

    cls.check_lifetimes()?;
    let parts = gen_epserde_parts(ctx, &cls, &field_types, &full_deser_fields);
    if ctx.attrs.is_zero_copy {
        return Ok(gen_zero_copy_impl(ctx, &parts));
    }

    let name = &ctx.derive_input.ident;
    Ok(gen_deep_copy_impl(
        ctx,
        &parts,
        "Structure",
        quote! {
            #(
                WriteWithNames::write(backend, stringify!(#field_names), &self.#field_names)?;
            )*
            Ok(())
        },
        quote! {
            Ok(#name{
                #( #field_names: <#field_types as DeserFullInner>::_deser_full_inner(backend)?, )*
            })
        },
        quote! {
            Ok(#name{
                #( #method_calls, )*
            })
        },
    ))
}
