/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Small [`syn`]-level utilities shared by the derive macros.

use quote::{ToTokens, quote};
use std::collections::HashSet;
use syn::{Data, DeriveInput, WhereClause, punctuated::Punctuated, spanned::Spanned, token};

/// Returns an empty where clause.
pub(crate) fn empty_where_clause() -> WhereClause {
    WhereClause {
        where_token: token::Where::default(),
        predicates: Punctuated::new(),
    }
}

/// Makes sure that the type has an empty where clause, returning an error if it
/// has one that is not empty, as it is not supported.
pub(crate) fn prepare_where_clause(input: &mut DeriveInput) -> syn::Result<()> {
    if let Some(where_clause) = &input.generics.where_clause {
        return Err(syn::Error::new_spanned(
            where_clause,
            "The derive macros do not support where clauses on the original type",
        ));
    }
    input.generics.make_where_clause();
    Ok(())
}

/// Returns a field name as a token stream.
///
/// This method takes care transparently of unnamed fields (i.e., fields of
/// tuple structs), and for this reason it can only return a
/// [`proc_macro2::TokenStream`] instead of a more specific type such as
/// [`struct@syn::Ident`].
pub(crate) fn get_field_name(field: &syn::Field, field_idx: usize) -> proc_macro2::TokenStream {
    field
        .ident
        .to_owned()
        .map(|x| x.to_token_stream())
        .unwrap_or_else(|| syn::Index::from(field_idx).to_token_stream())
}

/// Returns the types of all fields (for enums, of all variants), in order of
/// appearance.
pub(crate) fn field_types(data: &Data) -> Vec<&syn::Type> {
    match data {
        Data::Struct(s) => s.fields.iter().map(|f| &f.ty).collect(),
        Data::Enum(e) => e
            .variants
            .iter()
            .flat_map(|v| v.fields.iter().map(|f| &f.ty))
            .collect(),
        // Unions are rejected before generating any implementation
        Data::Union(_) => unreachable!("union types are not supported"),
    }
}

/// Returns the types of all fields (see [`field_types`]) without duplicates.
pub(crate) fn unique_field_types(data: &Data) -> Vec<&syn::Type> {
    let mut seen = HashSet::new();
    let mut types = field_types(data);
    types.retain(|ty| seen.insert(quote!(#ty).to_string()));
    types
}

/// Returns the most meaningful span to underline for a field type in a
/// diagnostic.
///
/// For a path type such as `std::ops::ControlFlow<F, E>` this is the span of
/// the final segment (the type constructor `ControlFlow`) rather than the
/// leading qualifier (`std`). The latter is what [`Spanned::span`] falls back
/// to on stable Rust, where multi-token spans cannot be joined
/// ([`proc_macro2::Span::join`] is unstable), so an unelaborated
/// `field_type.span()` underlines only the first token. Non-path types use
/// their natural span.
pub(crate) fn type_diag_span(ty: &syn::Type) -> proc_macro2::Span {
    if let syn::Type::Path(tp) = ty {
        if let Some(last) = tp.path.segments.last() {
            return last.ident.span();
        }
    }
    ty.span()
}

/// Returns the identifiers of type and const parameters, and the lifetime
/// parameters.
///
/// More in detail, returns a tuple containing:
///
/// - the identifiers of type and const parameters, in order of appearance (used
///   to generate associated (de)serialization type generics);
///
/// - the identifiers of type parameters as a set (used to identify fields whose
///   type is a type parameter);
///
/// - the const parameters (as [`struct@syn::ConstParam`], carrying both the
///   identifier and the type), in order of appearance, used to compute type
///   hashes and to validate the parameter lists of the type-level attributes;
///
/// - the lifetime parameters, in order of appearance (used to identify fields
///   whose type mentions one, and to generate associated (de)serialization
///   type generics).
pub(crate) fn get_type_const_params(
    input: &DeriveInput,
) -> (
    Vec<&syn::Ident>,
    HashSet<&syn::Ident>,
    Vec<&syn::ConstParam>,
    Vec<&syn::Lifetime>,
) {
    let mut type_const_params = vec![];
    let mut type_params = HashSet::new();
    let mut const_params = vec![];
    let mut lifetime_params = vec![];

    for param in &input.generics.params {
        match param {
            syn::GenericParam::Type(t) => {
                type_const_params.push(&t.ident);
                type_params.insert(&t.ident);
            }
            syn::GenericParam::Const(c) => {
                type_const_params.push(&c.ident);
                const_params.push(c);
            }
            syn::GenericParam::Lifetime(l) => lifetime_params.push(&l.lifetime),
        };
    }

    (
        type_const_params,
        type_params,
        const_params,
        lifetime_params,
    )
}

/// Returns an error if a zero-copy type has lifetime parameters.
///
/// A zero-copy type contains no references, and it must be `'static`, so a
/// lifetime parameter could only appear in a `PhantomData`.
pub(crate) fn check_zero_copy_lifetimes(
    lifetime_params: &[&syn::Lifetime],
    is_zero_copy: bool,
) -> syn::Result<()> {
    match lifetime_params.first() {
        Some(lifetime) if is_zero_copy => Err(syn::Error::new_spanned(
            lifetime,
            "zero-copy types cannot have lifetime parameters, as they contain no references",
        )),
        _ => Ok(()),
    }
}

/// Returns the lifetimes occurring in the given tokens, at any depth, in order
/// of appearance.
///
/// The test is syntactic: a lifetime is an apostrophe followed by an
/// identifier. As a lifetime name cannot shadow another one, an occurrence
/// with the name of a lifetime parameter of a type in the type of one of its
/// fields is an occurrence of the parameter.
pub(crate) fn lifetimes_in(tokens: proc_macro2::TokenStream) -> Vec<syn::Lifetime> {
    let mut lifetimes = vec![];
    let mut apostrophe = None;
    for token in tokens {
        match token {
            proc_macro2::TokenTree::Punct(punct) if punct.as_char() == '\'' => {
                apostrophe = Some(punct.span());
                continue;
            }
            proc_macro2::TokenTree::Ident(ident) => {
                if let Some(apostrophe) = apostrophe {
                    lifetimes.push(syn::Lifetime { apostrophe, ident });
                }
            }
            proc_macro2::TokenTree::Group(group) => lifetimes.extend(lifetimes_in(group.stream())),
            _ => {}
        }
        apostrophe = None;
    }
    lifetimes
}

/// Returns whether the given tokens contain, at any depth, an identifier in
/// `names` or `Self`.
///
/// Used to find field types involving type or const parameters or `Self`, which
/// cannot be named in free constants. The test is syntactic, so it might find
/// also types that do not involve them (e.g., types with a path segment with
/// the same name as a parameter).
pub(crate) fn mentions_any(tokens: proc_macro2::TokenStream, names: &[String]) -> bool {
    tokens.into_iter().any(|token| match token {
        proc_macro2::TokenTree::Ident(ident) => {
            ident == "Self" || names.iter().any(|name| ident == name)
        }
        proc_macro2::TokenTree::Group(group) => mentions_any(group.stream(), names),
        _ => false,
    })
}

/// Returns whether the given tokens contain `Self` at any depth (see
/// [`mentions_any`]).
pub(crate) fn mentions_self(tokens: proc_macro2::TokenStream) -> bool {
    mentions_any(tokens, &[])
}

/// Returns a compact rendering of a type for diagnostics (token streams
/// render with spaces around punctuation, as in `Vec < u8 >`).
pub(crate) fn type_string(ty: &syn::Type) -> String {
    let mut s = quote!(#ty).to_string();
    for (from, to) in [
        (" <", "<"),
        ("< ", "<"),
        (" >", ">"),
        (" ,", ","),
        (" :: ", "::"),
        (":: ", "::"),
        ("& ", "&"),
        ("[ ", "["),
        (" ]", "]"),
        (" ;", ";"),
        ("( ", "("),
        (" )", ")"),
    ] {
        s = s.replace(from, to);
    }
    s
}

/// Returns the given tokens with all spans (at any depth) set to the given
/// span.
pub(crate) fn respan(
    tokens: proc_macro2::TokenStream,
    span: proc_macro2::Span,
) -> proc_macro2::TokenStream {
    tokens
        .into_iter()
        .map(|mut token| {
            if let proc_macro2::TokenTree::Group(group) = &token {
                let mut new =
                    proc_macro2::Group::new(group.delimiter(), respan(group.stream(), span));
                new.set_span(span);
                token = proc_macro2::TokenTree::Group(new);
            } else {
                token.set_span(span);
            }
            token
        })
        .collect()
}
