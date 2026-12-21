/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! [`TypeInfo`] derive code for struct types.
//!
//! [`TypeInfo`]: derive@crate::TypeInfo

use quote::quote;

use super::{TypeInfoContext, gen_type_info_traits};
use crate::utils::get_field_name;

/// [`TypeInfo`] derive code for struct types.
///
/// [`TypeInfo`]: derive@crate::TypeInfo
pub(crate) fn gen_struct_type_info_impl(
    ctx: TypeInfoContext,
    s: &syn::DataStruct,
) -> proc_macro2::TokenStream {
    let field_types: Vec<_> = s.fields.iter().map(|field| &field.ty).collect();

    // Hash in first all field names and then all field types
    let name_hashes = s.fields.iter().enumerate().map(|(field_idx, field)| {
        let field_name = get_field_name(field, field_idx);
        quote! { ::epserde::traits::hash_str(hasher, ::core::stringify!(#field_name)); }
    });
    let type_hashes = field_types.iter().map(|field_type| {
        let hashed_type = ctx.hashed_type(field_type);
        quote! { <#hashed_type as TypeHash>::type_hash(hasher); }
    });
    let type_hashes: Vec<_> = name_hashes.chain(type_hashes).collect();

    let align_hash = field_types
        .iter()
        .map(|field_type| ctx.gen_field_align_hash(field_type))
        .collect();

    gen_type_info_traits(ctx, &field_types, &type_hashes, &[align_hash])
}
