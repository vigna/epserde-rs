/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Code generation shared by the struct and enum paths of the derive.

use quote::quote;
use std::collections::HashSet;
use syn::{Data, WhereClause};

use super::EpserdeContext;
use super::bounds::{
    WhereClauses, bound_ser_deser_types, gen_generics_for_deser_type, gen_generics_for_ser_type,
    gen_ser_deser_where_clauses,
};
use super::checked::gen_assertion_constants;
use super::checks::{gen_fixed_point_check, gen_full_copy_consistency_check, gen_seq_deep_check};
use super::classify::{FieldClassification, push_conflict_idents};
use super::padding::gen_padding_items;
use super::valid_bits::{gen_tag_def, gen_valid_bits_items};
use crate::utils::{get_field_name, type_diag_span, unique_field_types};

/// The parts of the derived `SerInner` and deserialization implementations that
/// are computed identically for structs and enums from the classification of
/// their fields.
///
/// Instances are built by [`gen_epserde_parts`].
pub(crate) struct EpserdeParts {
    /// The generic arguments of the serialization type (see
    /// [`gen_generics_for_ser_type`]).
    pub(crate) generics_for_ser_type: Vec<proc_macro2::TokenStream>,
    /// The generic arguments of the deserialization type (see
    /// [`gen_generics_for_deser_type`]).
    pub(crate) generics_for_deser_type: Vec<proc_macro2::TokenStream>,
    /// The fixed-point assertion (see [`gen_fixed_point_check`]).
    pub(crate) fixed_point_check: proc_macro2::TokenStream,
    /// The full-copy consistency assertion (see
    /// [`gen_full_copy_consistency_check`]).
    pub(crate) full_copy_consistency_check: proc_macro2::TokenStream,
    /// The ε-copy stability assertion (see [`gen_seq_deep_check`]).
    pub(crate) seq_deep_check: proc_macro2::TokenStream,
    /// The operand of the could-be-zero-copy assertion: whether all fields are
    /// zero-copy. It does not depend on `repr(C)`, so the assertion concerns
    /// also the types that are only missing it.
    pub(crate) could_be_zero_copy: proc_macro2::TokenStream,
    /// The where clause of the `SerInner` implementation.
    pub(crate) ser_where_clause: WhereClause,
    /// The where clause of the `Deser` implementation.
    pub(crate) deser_where_clause: WhereClause,
    /// The where clause of the `DeserFullInner` implementation.
    pub(crate) deser_full_where_clause: WhereClause,
    /// The where clause of the `DeserEpsInner` implementation.
    pub(crate) deser_eps_where_clause: WhereClause,
    /// The types of the ε-copy fields (for enums, of all variants): only
    /// their data is referenced by a deserialized instance, as full-copy
    /// fields are copied.
    pub(crate) eps_field_types: Vec<syn::Type>,
    /// Whether each field (for enums, of all variants) is full-copy.
    pub(crate) full_deser_fields: Vec<bool>,
    /// Whether the deserialization type contains the deserialization type of
    /// a parameter, that is, whether the type has ε-copy type parameters. If
    /// it does not, the compiler can check its covariance.
    pub(crate) has_eps_params: bool,
}

/// Computes the [`EpserdeParts`] of the derived implementations from the
/// classification of the fields.
///
/// `field_types` contains the types of all fields (for enums, of all
/// variants), and `full_deser_fields[i]` is `true` when `field_types[i]` is
/// full-copy.
pub(crate) fn gen_epserde_parts(
    ctx: &EpserdeContext,
    cls: &FieldClassification,
    field_types: &[&syn::Type],
    full_deser_fields: &[bool],
) -> EpserdeParts {
    // SerType substitutes every replaceable parameter: the union of the ε-copy
    // and full-copy parameters.
    let params: HashSet<&syn::Ident> = cls.eps_params.union(&cls.full_params).copied().collect();
    let generics_for_deser_type =
        gen_generics_for_deser_type(ctx, &cls.eps_params, &cls.eps_lifetimes);
    let generics_for_ser_type = gen_generics_for_ser_type(ctx, &params);
    // A type parameter that is both ε-copy and full-copy produces
    // a slot mismatch in the generated _deser_eps_inner: one occurrence
    // becomes <T as Deser>::Type<'_>, the other stays as T. The
    // user can resolve the conflict with a bound that forces Deser::Type<'_>
    // = T (which holds for primitive types). The assertion below requests
    // EitherFullOrEpsCopy for each conflicting parameter so that, when the
    // bound is missing, the on_unimplemented message points at the fix
    // instead of leaving the user with rustc's raw slot mismatch. Each
    // conflicting parameter is re-spanned to the ε-copy field that uses it,
    // so the diagnostic points at that field.
    let mut conflict_params: Vec<syn::Ident> = vec![];
    push_conflict_idents(
        &cls.eps_params,
        &cls.full_params,
        &cls.eps_field_spans,
        &mut conflict_params,
    );
    // The same happens for an ε-copy parameter that occurs also inside a
    // reference, where it is left verbatim, but the remedies are different
    let mut ref_conflict_params: Vec<syn::Ident> = vec![];
    push_conflict_idents(
        &cls.eps_params,
        &cls.ref_params,
        &cls.eps_field_spans,
        &mut ref_conflict_params,
    );
    let fixed_point_check = gen_fixed_point_check(&conflict_params, &ref_conflict_params);
    // The assertions of ε-copy deserialization do not concern a type that
    // supports full-copy deserialization only
    let seq_deep_check = if ctx.attrs.deser_eps {
        gen_seq_deep_check(
            &cls.seq_deep_idents,
            &ctx.generics_for_impl,
            ctx.where_clause,
        )
    } else {
        quote!()
    };
    // A type with lifetime parameters cannot be zero-copy, so there is nothing
    // to suggest
    let could_be_zero_copy = if ctx.lifetime_params.is_empty() {
        quote!(true #(&& <#field_types as ::epserde::ser::SerInner>::IS_ZERO_COPY)*)
    } else {
        quote!(false)
    };
    let WhereClauses {
        mut ser,
        mut deser,
        mut deser_full,
        mut deser_eps,
    } = gen_ser_deser_where_clauses(ctx.where_clause, field_types, full_deser_fields);

    // Add user-specified bounds from #[epserde(bound(...))]. Those for
    // deserialization concern deserialization types, so they apply to the
    // two implementations in which the replacement happens: full-copy
    // deserialization returns Self.
    ser.predicates.extend(ctx.attrs.ser_bounds.iter().cloned());
    for where_clause in [&mut deser, &mut deser_eps] {
        where_clause
            .predicates
            .extend(ctx.attrs.deser_bounds.iter().cloned());
    }

    // The field-type bounds of ε-copy fields have been skipped (see
    // gen_ser_deser_where_clauses), so we bound the parameters instead: T:
    // SerInner for every parameter substituted in SerType; T: Deser
    // and T: DeserEpsInner, in the respective implementations, for every
    // ε-copy parameter; and T: DeserFullInner, in the DeserEpsInner
    // implementation, for every parameter listed in full_copy(...) that occurs
    // in an ε-copy field, as the type of the field holds it full-copy.
    for ident in &params {
        ser.predicates.push(syn::parse_quote!(
            #ident: ::epserde::ser::SerInner
        ));
    }
    for ident in &cls.deser_inner_params {
        if cls.eps_params.contains(ident) {
            deser.predicates.push(syn::parse_quote!(
                #ident: ::epserde::deser::Deser
            ));
            deser_eps.predicates.push(syn::parse_quote!(
                #ident: ::epserde::deser::DeserEpsInner
            ));
        } else {
            deser_eps.predicates.push(syn::parse_quote!(
                #ident: ::epserde::deser::DeserFullInner
            ));
        }
    }

    // If a parameter that must be deep-copy is not declared as such, the
    // assertion generated by gen_seq_deep_check fails: we bound the
    // parameter in the implementations, so that they compile, and the
    // error of the assertion is the only one. With a ZeroCopy bound the
    // two bounds would be contradictory, causing more errors.
    if ctx.attrs.deser_eps {
        let generics = &ctx.derive_input.generics;
        for param in generics.type_params() {
            let ident = &param.ident;
            if cls.seq_deep_idents.contains(ident) && !has_copy_type_bound(generics, param) {
                for where_clause in [&mut ser, &mut deser, &mut deser_full, &mut deser_eps] {
                    where_clause.predicates.push(syn::parse_quote!(
                        #ident: ::epserde::traits::DeepCopy
                    ));
                }
            }
        }
    }

    bound_ser_deser_types(
        ctx.derive_input,
        &params,
        &cls.eps_params,
        &cls.eps_lifetimes,
        &mut ser,
        &mut [&mut deser, &mut deser_eps],
    );

    // The parameters listed in full_copy(...) that occur in an ε-copy field
    let pinned_params: Vec<&syn::Ident> = cls
        .deser_inner_params
        .iter()
        .filter(|ident| !cls.eps_params.contains(*ident))
        .copied()
        .collect();
    let full_copy_consistency_check = if ctx.attrs.deser_eps {
        gen_full_copy_consistency_check(
            ctx,
            &cls.full_copy_check_fields,
            &deser_eps,
            &pinned_params,
        )
    } else {
        quote!()
    };

    EpserdeParts {
        generics_for_ser_type,
        generics_for_deser_type,
        fixed_point_check,
        full_copy_consistency_check,
        seq_deep_check,
        could_be_zero_copy,
        ser_where_clause: ser,
        deser_where_clause: deser,
        deser_full_where_clause: deser_full,
        deser_eps_where_clause: deser_eps,
        eps_field_types: field_types
            .iter()
            .zip(full_deser_fields)
            .filter(|&(_, &is_full)| !is_full)
            .map(|(&field_type, _)| field_type.clone())
            .collect(),
        full_deser_fields: full_deser_fields.to_vec(),
        has_eps_params: !cls.eps_params.is_empty(),
    }
}

/// Returns whether a type parameter is declared with a bound whose name is
/// `DeepCopy` or `ZeroCopy`, either in the list of the parameters or in the
/// where clause.
///
/// This is a weak check, as the bound might be a trait of the user with the
/// same name, or be implied by another bound, but the result has an effect on
/// the number of errors only.
fn has_copy_type_bound(generics: &syn::Generics, param: &syn::TypeParam) -> bool {
    let where_bounds = generics
        .where_clause
        .iter()
        .flat_map(|clause| &clause.predicates)
        .filter_map(|pred| match pred {
            syn::WherePredicate::Type(pred) => Some(pred),
            _ => None,
        })
        .filter(|pred| {
            matches!(&pred.bounded_ty, syn::Type::Path(ty)
                if ty.qself.is_none() && ty.path.is_ident(&param.ident))
        })
        .flat_map(|pred| &pred.bounds);
    param.bounds.iter().chain(where_bounds).any(|bound| {
        matches!(bound, syn::TypeParamBound::Trait(bound)
        if bound.path.segments.last().is_some_and(|segment| {
            segment.ident == "DeepCopy" || segment.ident == "ZeroCopy"
        }))
    })
}

/// Generates the `CopyType`, `ZeroCopy`, `SerInner`, and deserialization
/// implementations of a zero-copy type.
///
/// The generated code is identical for structs and enums: a zero-copy type is
/// (de)serialized as raw bytes by the zero-copy helpers, so the implementations
/// contain no per-field or per-variant code.
pub(crate) fn gen_zero_copy_impl(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    let name = &ctx.derive_input.ident;
    let generics_for_impl = &ctx.generics_for_impl;
    let generics_for_type = &ctx.generics_for_type;
    let where_clause = &ctx.where_clause;

    // All the implementations require that the types of the fields are
    // zero-copy
    let mut fields_where_clause = (*where_clause).clone();
    for ty in unique_field_types(&ctx.derive_input.data) {
        fields_where_clause
            .predicates
            .push(syn::parse_quote!(#ty: ::epserde::traits::ZeroCopy));
    }
    // The supertraits Copy and 'static of ZeroCopy depend on the parameters of
    // the type, which might not appear as types of fields
    let mut zero_copy_where_clause = fields_where_clause.clone();
    zero_copy_where_clause
        .predicates
        .push(syn::parse_quote!(Self: ::core::marker::Copy + 'static));
    let valid_bits_items = gen_valid_bits_items(ctx);
    let padding_items = gen_padding_items(ctx);
    // The mirror of the tag of an enum, used by the items of ZeroCopy
    let tag_def = match &ctx.derive_input.data {
        Data::Enum(e) => gen_tag_def(ctx, e),
        _ => quote!(),
    };
    let assertion_constants = gen_assertion_constants(ctx);

    quote! {
        #[automatically_derived]
        impl #generics_for_impl ::epserde::traits::CopyType for #name #generics_for_type #where_clause {
            type Copy = ::epserde::traits::Zero;
        }

        // SAFETY: the type is repr(C), or the derive would have returned an
        // error, so its layout is fixed, and the types of its fields are
        // zero-copy, by the where clause; the items are computed from the
        // layout of the type and from the items of the types of the fields.
        // The fields are those of the declaration, as ANY_BITS checks
        const _: () = {
            #tag_def

            #[automatically_derived]
            unsafe impl #generics_for_impl ::epserde::traits::ZeroCopy for #name #generics_for_type #zero_copy_where_clause {
                #valid_bits_items

                #padding_items
            }
        };

        #[automatically_derived]
        impl #generics_for_impl ::epserde::ser::SerInner for #name #generics_for_type #fields_where_clause {
            type SerType = Self;
            const IS_ZERO_COPY: bool = true;

            #assertion_constants

            fn _ser_inner(&self, backend: &mut impl ::epserde::ser::WriteWithNames) -> ::epserde::ser::Result<()> {
                ::epserde::ser::helpers::ser_zero(backend, self)
            }
        }

        #[automatically_derived]
        impl #generics_for_impl ::epserde::deser::Deser for #name #generics_for_type #fields_where_clause
        {
            type Type<'__epserde__desertype> = &'__epserde__desertype Self;

            #[inline(always)]
            fn __check_covariance<'__epserde__long: '__epserde__short, '__epserde__short>(
                proof: ::epserde::deser::CovariantProof<Self::Type<'__epserde__long>>,
            ) -> ::epserde::deser::CovariantProof<Self::Type<'__epserde__short>> {
                proof
            }
        }

        #[automatically_derived]
        impl #generics_for_impl ::epserde::deser::DeserFullInner for #name #generics_for_type #fields_where_clause
        {
            fn _deser_full_inner<__Epserde__Backend: ::epserde::deser::ReadWithPos>(
                backend: &mut __Epserde__Backend,
            ) -> ::core::result::Result<Self, ::epserde::deser::Error> {
                ::epserde::deser::helpers::deser_full_zero::<Self, _>(backend)
            }
        }

        #[automatically_derived]
        impl #generics_for_impl ::epserde::deser::DeserEpsInner for #name #generics_for_type #fields_where_clause
        {
            const EPS_ALIGN_OF: usize = ::epserde::deser::__max_align(
                ::core::mem::align_of::<Self>(),
                <Self as ::epserde::traits::PadTo>::PAD_TO,
            );

            fn _deser_eps_inner<'__epserde__deser__eps, const __EPSERDE__CHECKED: bool>(
                backend: &mut ::epserde::deser::SliceWithPos<'__epserde__deser__eps, __EPSERDE__CHECKED>,
            ) -> ::core::result::Result<Self::Type<'__epserde__deser__eps>, ::epserde::deser::Error>
            {
                ::epserde::deser::helpers::deser_eps_zero::<Self, __EPSERDE__CHECKED>(backend)
            }
        }
    }
}

/// Returns whether a type is syntactically `PhantomData`.
///
/// This is a weak check, as a user could define its own `PhantomData`, but the
/// generated code does not compile in that case. Note that we must accept a
/// leading colon, as in `::core::marker::PhantomData`, mirroring the
/// replaceable-parameter walk.
fn is_phantom_data(ty: &syn::Type) -> bool {
    matches!(
        ty,
        syn::Type::Path(syn::TypePath { qself: None, path })
            if path.segments.last().is_some_and(|segment| segment.ident == "PhantomData")
    )
}

/// Generates the per-field initializer used inside the derived
/// `_deser_eps_inner` body's struct literal.
///
/// For each field this is either a `_deser_full_inner` call, a
/// `_deser_eps_inner` call, or a literal `PhantomData`. The choice
/// between `_deser_full_inner` and `_deser_eps_inner` is taken by the
/// caller via `deser_full`; the `PhantomData` branch overrides that choice
/// based on the field type.
///
/// The type of `field_name` is [`proc_macro2::TokenStream`] because it can be
/// either an identifier (for named fields) or an index (for unnamed fields).
pub(crate) fn gen_eps_deser_method_call(
    field_name: &proc_macro2::TokenStream,
    field_type: &syn::Type,
    deser_full: bool,
) -> proc_macro2::TokenStream {
    if is_phantom_data(field_type) {
        // PhantomData<...> is handled natively: emit a literal PhantomData
        // whose generic parameter is inferred from the surrounding
        // Self::Type<'a> struct literal.
        return syn::parse_quote!(#field_name: ::core::marker::PhantomData);
    }

    if deser_full {
        syn::parse_quote!(#field_name: <#field_type as DeserFullInner>::_deser_full_inner(backend)?)
    } else {
        syn::parse_quote!(#field_name: <#field_type as DeserEpsInner>::_deser_eps_inner(backend)?)
    }
}

/// Generates the check of the types of the fields in the deserialization type
/// (the *slots*) on which the covariance check of a type relies.
///
/// The slot of a full-copy field must be the type of the field, and that of an
/// ε-copy field must be the deserialization type of the type of the field.
/// Without this check, as the code building an instance of the deserialization
/// type coerces the value of each field to the type of the slot, a slot
/// containing a projection (e.g., `T::Assoc`) might be a different type, and
/// not be covariant in the lifetime.
///
/// The check is a closure, never called, matching a mutable reference to an
/// instance, so the types of the slots are provided by the compiler.
fn gen_slot_check(ctx: &EpserdeContext, full_deser_fields: &[bool]) -> proc_macro2::TokenStream {
    let mut full_deser_fields = full_deser_fields.iter();
    let value_type = quote!(&mut Self::Type<'__epserde__long>);
    gen_slot_match(ctx, &value_type, |ty, binding| {
        let deser_full = *full_deser_fields.next().unwrap();
        if is_phantom_data(ty) {
            return quote!(::epserde::deser::__check_phantom_slot(#binding););
        }
        let expected = if deser_full {
            quote!(#ty)
        } else {
            quote!(<#ty as ::epserde::deser::Deser>::Type<'__epserde__long>)
        };
        let slot = quote::format_ident!("__epserde__slot", span = proc_macro2::Span::mixed_site());
        // The type of the slot must be inferred by a separate
        // statement, or the reference might be coerced
        quote::quote_spanned! {type_diag_span(ty)=>
            let #slot = ::epserde::deser::__slot_type(#binding);
            ::epserde::deser::__check_slot::<_, #expected>(#slot);
        }
    })
}

/// Generates a closure, never called, matching a value of type `value_type`,
/// and containing for each field the code returned by `check` on the type of
/// the field and on the identifier to which the slot is bound.
///
/// The type `value_type` is the type itself, a deserialization type of the type,
/// or a mutable reference to one of them; in the last case, identifiers are
/// bound to references to the slots.
pub(crate) fn gen_slot_match(
    ctx: &EpserdeContext,
    value_type: &proc_macro2::TokenStream,
    mut check: impl FnMut(&syn::Type, &syn::Ident) -> proc_macro2::TokenStream,
) -> proc_macro2::TokenStream {
    let name = &ctx.derive_input.ident;
    let mut gen_arm = |path: proc_macro2::TokenStream, fields: &syn::Fields| {
        let mut names = vec![];
        let mut bindings = vec![];
        let mut checks = vec![];
        for (field_idx, field) in fields.iter().enumerate() {
            let binding = quote::format_ident!(
                "__epserde__field__{field_idx}",
                span = proc_macro2::Span::mixed_site()
            );
            checks.push(check(&field.ty, &binding));
            names.push(get_field_name(field, field_idx));
            bindings.push(binding);
        }
        quote!(#path { #(#names: #bindings,)* } => { #(#checks)* })
    };
    let arms: Vec<_> = match &ctx.derive_input.data {
        Data::Struct(s) => vec![gen_arm(quote!(#name), &s.fields)],
        Data::Enum(e) => e
            .variants
            .iter()
            .map(|v| {
                let ident = &v.ident;
                gen_arm(quote!(#name::#ident), &v.fields)
            })
            .collect(),
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    };
    quote! {
        let _ = |value: #value_type| match value {
            #(#arms)*
        };
    }
}

/// Generates the `CopyType`, `SerInner`, and deserialization implementations of
/// a deep-copy type, which for structs and enums differ only in the bodies of
/// `_ser_inner`, `_deser_full_inner`, and `_deser_eps_inner`.
///
/// `kind` is the kind of type to be used in diagnostics.
pub(crate) fn gen_deep_copy_impl(
    ctx: &EpserdeContext,
    parts: &EpserdeParts,
    kind: &str,
    ser_body: proc_macro2::TokenStream,
    full_body: proc_macro2::TokenStream,
    eps_body: proc_macro2::TokenStream,
) -> proc_macro2::TokenStream {
    let name = &ctx.derive_input.ident;
    let generics_for_impl = &ctx.generics_for_impl;
    let generics_for_type = &ctx.generics_for_type;
    let where_clause = &ctx.where_clause;
    let is_deep_copy = ctx.attrs.is_deep_copy;
    let assertion_constants = gen_assertion_constants(ctx);
    let msg = format!(
        "{kind} `{name}` could be zero-copy, but it has not been declared as such; use either `#[epserde(zero_copy)]` or `#[epserde(deep_copy)]` to silence this error"
    );
    let EpserdeParts {
        generics_for_ser_type,
        generics_for_deser_type,
        fixed_point_check,
        full_copy_consistency_check,
        seq_deep_check,
        could_be_zero_copy,
        ser_where_clause,
        deser_where_clause,
        deser_full_where_clause,
        deser_eps_where_clause,
        eps_field_types,
        full_deser_fields,
        has_eps_params,
    } = parts;

    let check_covariance = if *has_eps_params {
        let slot_check = gen_slot_check(ctx, full_deser_fields);
        quote! {
            #[allow(clippy::useless_transmute)]
            #[inline(always)]
            fn __check_covariance<'__epserde__long: '__epserde__short, '__epserde__short>(
                proof: ::epserde::deser::CovariantProof<Self::Type<'__epserde__long>>,
            ) -> ::epserde::deser::CovariantProof<Self::Type<'__epserde__short>> {
                #slot_check
                #(
                    ::epserde::deser::__check_type_covariance::<#eps_field_types>();
                )*
                // SAFETY: structs and enums are covariant in all their fields.
                // The compiler checks in the closure above that the slot of a
                // full-copy field is the type of the field, which does not
                // depend on the lifetime (but for PhantomData fields, which
                // are zero-sized, so their variance is ignored), and that the
                // slot of an ε-copy field is the DeserType of the type of the
                // field, which is covariant (enforced by its own
                // __check_covariance, which is called above).
                unsafe { ::core::mem::transmute(proof) }
            }
        }
    } else {
        // The deserialization type contains no deserialization type of a
        // parameter, so the compiler knows its variance, and accepts the
        // coercion only if it is covariant
        quote! {
            #[inline(always)]
            fn __check_covariance<'__epserde__long: '__epserde__short, '__epserde__short>(
                proof: ::epserde::deser::CovariantProof<Self::Type<'__epserde__long>>,
            ) -> ::epserde::deser::CovariantProof<Self::Type<'__epserde__short>> {
                proof
            }
        }
    };

    // The implementations of the kinds of deserialization selected by the
    // attribute deser(...): both kinds, without the attribute. The
    // deserialization type exists only with ε-copy deserialization
    let deser_impl = ctx.attrs.deser_eps.then(|| {
        quote! {
            #[automatically_derived]
            impl #generics_for_impl ::epserde::deser::Deser for #name #generics_for_type #deser_where_clause {
                type Type<'__epserde__desertype> = #name<#(#generics_for_deser_type,)*>;

                #check_covariance
            }
        }
    });
    let deser_full_impl = ctx.attrs.deser_full.then(|| {
        quote! {
            #[automatically_derived]
            impl #generics_for_impl ::epserde::deser::DeserFullInner for #name #generics_for_type #deser_full_where_clause {
                fn _deser_full_inner<__Epserde__Backend: ::epserde::deser::ReadWithPos>(
                    backend: &mut __Epserde__Backend,
                ) -> ::core::result::Result<Self, ::epserde::deser::Error> {
                    use ::epserde::deser::DeserFullInner;

                    #full_body
                }
            }
        }
    });
    let deser_eps_impl = ctx.attrs.deser_eps.then(|| {
        quote! {
            #[automatically_derived]
            impl #generics_for_impl ::epserde::deser::DeserEpsInner for #name #generics_for_type #deser_eps_where_clause {
                const EPS_ALIGN_OF: usize = {
                    #[allow(unused_mut)]
                    let mut eps_align_of = 1;
                    #(
                        eps_align_of = ::epserde::deser::__max_align(
                            eps_align_of,
                            <#eps_field_types as ::epserde::deser::DeserEpsInner>::EPS_ALIGN_OF,
                        );
                    )*
                    eps_align_of
                };

                fn _deser_eps_inner<'__epserde__deser__eps, const __EPSERDE__CHECKED: bool>(
                    backend: &mut ::epserde::deser::SliceWithPos<'__epserde__deser__eps, __EPSERDE__CHECKED>,
                ) -> ::core::result::Result<Self::Type<'__epserde__deser__eps>, ::epserde::deser::Error>
                {
                    #[allow(unused_imports)]
                    use ::epserde::deser::{DeserEpsInner, DeserFullInner};

                    #fixed_point_check

                    #eps_body
                }
            }
        }
    });

    quote! {
        #seq_deep_check

        #full_copy_consistency_check

        #[automatically_derived]
        impl #generics_for_impl ::epserde::traits::CopyType for #name #generics_for_type #where_clause {
            type Copy = ::epserde::traits::Deep;
        }

        #[automatically_derived]
        impl #generics_for_impl ::epserde::ser::SerInner for #name #generics_for_type #ser_where_clause {
            type SerType = #name<#(#generics_for_ser_type,)*>;

            #assertion_constants

            fn _ser_inner(&self, backend: &mut impl ::epserde::ser::WriteWithNames) -> ::epserde::ser::Result<()> {
                use ::epserde::ser::WriteWithNames;

                // Check whether the type could be zero-copy but it is not
                // declared as such, and the attribute #[epserde(deep_copy)]
                // is missing
                const { assert!(!(! #is_deep_copy && #could_be_zero_copy), #msg); }

                #ser_body
            }
        }

        #deser_full_impl

        #deser_eps_impl

        // Last, so that its errors follow the more specific ones
        #deser_impl
    }
}
