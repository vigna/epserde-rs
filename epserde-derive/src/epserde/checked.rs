/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Generation of the constants of `SerInner` on which the assertions are
//! based, and of the assertions of the attributes `#[epserde(no_padding)]`,
//! `#[epserde(no_bit_scan)]`, and `#[epserde(no_utf8_scan)]`.

use super::EpserdeContext;
use super::padding::gen_layout_padding;
use super::valid_bits::gen_tag_def;
use crate::utils::{mentions_any, mentions_self, respan, type_string, unique_field_types};
use quote::{quote, quote_spanned};
use syn::{Data, fold::Fold, spanned::Spanned};

/// A function returning the message of an assertion for a subject (a field
/// type, or an instantiation) and a pronoun or name for the type.
type Message = Box<dyn Fn(&str, &str) -> String>;

/// An attribute asserting a property of a type.
struct Assertion {
    /// The trait containing the constant the attribute asserts.
    trait_: proc_macro2::TokenStream,
    /// The constant the attribute asserts.
    constant: proc_macro2::TokenStream,
    /// The message of the assertion.
    msg: Message,
}

/// Returns the error for an attribute that is meaningless, or cannot hold, on
/// a zero-copy type, if there is one.
fn invalid_attribute(ctx: &EpserdeContext) -> Option<syn::Error> {
    let name = &ctx.derive_input.ident;
    if ctx.attrs.is_zero_copy && ctx.attrs.no_utf8_scan {
        return Some(syn::Error::new_spanned(
            name,
            format!(
                "`#[epserde(no_utf8_scan)]` cannot be used on zero-copy type `{name}`, as zero-copy types contain no strings"
            ),
        ));
    }
    if ctx.attrs.is_zero_copy
        && matches!(ctx.derive_input.data, Data::Enum(_))
        && ctx.attrs.no_bit_scan
    {
        return Some(syn::Error::new_spanned(
            name,
            format!(
                "the tags of zero-copy enum `{name}` have invalid bit patterns, so checked deserialization validates the elements of a sequence of `{name}`, in time linear in its length: `#[epserde(no_bit_scan)]` cannot hold"
            ),
        ));
    }
    None
}

/// Replaces the lifetime parameters of the type with `'static`.
struct StaticLifetimes<'a>(&'a [&'a syn::Lifetime]);

impl Fold for StaticLifetimes<'_> {
    fn fold_lifetime(&mut self, lifetime: syn::Lifetime) -> syn::Lifetime {
        if self.0.contains(&&lifetime) {
            syn::Lifetime::new("'static", lifetime.span())
        } else {
            lifetime
        }
    }
}

/// Returns the assertions made by the attributes of the type.
fn assertions(ctx: &EpserdeContext) -> Vec<Assertion> {
    let name = ctx.derive_input.ident.to_string();
    let ser_inner = quote!(::epserde::ser::SerInner);
    let zero_copy = quote!(::epserde::traits::ZeroCopy);
    let is_zero_copy = ctx.attrs.is_zero_copy;
    let mut assertions = Vec::new();
    if ctx.attrs.no_padding {
        let name = name.clone();
        assertions.push(Assertion {
            trait_: ser_inner.clone(),
            constant: quote!(NO_PADDING),
            msg: Box::new(move |subject, _| {
                format!(
                    "serialization of {subject} of `{name}` copies zero-copy values to replace their padding with zeros (`#[epserde(no_padding)]`)"
                )
            }),
        });
    }
    // A zero-copy type contains no sequences, so on zero-copy types the
    // attribute asserts that sequences of the type are not validated
    if ctx.attrs.no_bit_scan && is_zero_copy {
        let name = name.clone();
        assertions.push(Assertion {
            trait_: zero_copy,
            constant: quote!(ANY_BITS),
            msg: Box::new(move |subject, this| {
                let subject = format!("{}{}", subject[..1].to_uppercase(), &subject[1..]);
                format!(
                    "{subject} of zero-copy type `{name}` has invalid bit patterns, so checked deserialization validates the elements of a sequence of {this}, in time linear in its length (`#[epserde(no_bit_scan)]`)"
                )
            }),
        });
    }
    if ctx.attrs.no_bit_scan && !is_zero_copy {
        let name = name.clone();
        assertions.push(Assertion {
            trait_: ser_inner.clone(),
            constant: quote!(NO_BIT_SCAN),
            msg: Box::new(move |subject, _| {
                format!(
                    "checked deserialization of {subject} of `{name}` validates the elements of a sequence of zero-copy values whose type has invalid bit patterns, in time linear in its length (`#[epserde(no_bit_scan)]`)"
                )
            }),
        });
    }
    if ctx.attrs.no_utf8_scan {
        assertions.push(Assertion {
            trait_: ser_inner,
            constant: quote!(NO_UTF8_SCAN),
            msg: Box::new(move |subject, _| {
                format!(
                    "checked deserialization of {subject} of `{name}` checks that strings are valid UTF-8, in time linear in their length (`#[epserde(no_utf8_scan)]`)"
                )
            }),
        });
    }
    assertions
}

/// Generates the definition of the constants `NO_PADDING`, `NO_BIT_SCAN`,
/// `NO_UTF8_SCAN`, and `ASSERTIONS` of the implementation of `SerInner`.
///
/// The constants chain those of the types of the fields. Moreover, for a type
/// with type or const parameters the constant `ASSERTIONS` checks the
/// attributes on the instantiations used with a safe method; types without
/// such parameters are completely checked by the assertions on the types of
/// the fields (see [`gen_attribute_assertions`]), and repeating the assertions
/// would duplicate the errors.
pub(crate) fn gen_assertion_constants(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    // All field types, in order of appearance, and without duplicates
    let field_types = unique_field_types(&ctx.derive_input.data);

    // The expression combined with the constants SerInner::NO_PADDING of the
    // fields: for a zero-copy type, it is ZeroCopy::NO_PADDING_BYTES, which
    // takes into account also the padding between fields
    let no_padding = if ctx.attrs.is_zero_copy {
        quote!(<Self as ::epserde::traits::ZeroCopy>::NO_PADDING_BYTES)
    } else {
        quote!(true)
    };

    let mut instance_asserts = proc_macro2::TokenStream::new();
    if !ctx.type_const_params.is_empty() && invalid_attribute(ctx).is_none() {
        for Assertion {
            trait_,
            constant,
            msg,
        } in assertions(ctx)
        {
            let msg = msg("an instantiation", "it");
            instance_asserts.extend(quote! { assert!(<Self as #trait_>::#constant, #msg); });
        }
    }

    // The hidden macro __chain_constants! defines the four constants, chaining
    // those of the types of the fields; the public macro chain_constants!,
    // used by hand-written implementations, expands to it, too
    quote! {
        ::epserde::__chain_constants!(
            [#(#field_types),*] { #no_padding } { #instance_asserts }
        );
    }
}

/// Generates the assertions of the attributes `#[epserde(no_padding)]`,
/// `#[epserde(no_bit_scan)]`, and `#[epserde(no_utf8_scan)]` that are checked
/// when the type is defined.
///
/// If one of the attributes is present, the output contains free constants
/// that check it, also with `cargo check`, on the types of the fields not
/// involving type or const parameters (the lifetime parameters of the type
/// are replaced by `'static`, as the constants do not depend on them). What
/// depends on the parameters is checked on the instantiations used with a
/// safe method, by the constant
/// `SerInner::ASSERTIONS` (see [`gen_assertion_constants`]).
pub(crate) fn gen_attribute_assertions(ctx: &EpserdeContext) -> proc_macro2::TokenStream {
    let input = ctx.derive_input;
    let name = &input.ident;
    let name_str = name.to_string();

    if let Some(error) = invalid_attribute(ctx) {
        return error.to_compile_error();
    }

    // All field types, in order of appearance, and without duplicates
    let field_types = unique_field_types(&input.data);
    let is_enum = matches!(input.data, Data::Enum(_));

    // The types of the fields on which the attributes can be checked when the
    // type is defined, that is, those not involving type or const parameters.
    // All the assertions are spanned at the field type, so that errors point
    // at the field
    let params: Vec<String> = ctx
        .type_const_params
        .iter()
        .map(|p| p.to_string())
        .collect();
    // Each type is paired with the type naming it in a constant: a lifetime
    // parameter cannot be named there, and the constants of a type do not
    // depend on lifetimes, so the lifetime parameters are replaced by 'static
    let mut static_lifetimes = StaticLifetimes(&ctx.lifetime_params);
    let assertable: Vec<(&syn::Type, syn::Type)> = field_types
        .iter()
        .copied()
        .filter(|ty| params.is_empty() || !mentions_any(quote!(#ty), &params))
        .map(|ty| (ty, static_lifetimes.fold_type(ty.clone())))
        .collect();
    let any_attribute = ctx.attrs.no_padding || ctx.attrs.no_bit_scan || ctx.attrs.no_utf8_scan;
    // The assertions on the types not mentioning Self: each one is a free
    // constant
    let mut asserts = proc_macro2::TokenStream::new();
    // The assertions on the types mentioning Self, which cannot be named in a
    // free constant: they are statements, which we put below in the
    // implementation of a local trait. They are present only if the type has no
    // parameters
    let mut self_asserts = proc_macro2::TokenStream::new();
    // Adds the evaluation of a constant expression of unit type
    let mut push_assert = |ty: &syn::Type, expr: proc_macro2::TokenStream| {
        if mentions_self(quote!(#ty)) {
            self_asserts.extend(quote_spanned! {ty.span()=> let () = #expr; });
        } else {
            asserts.extend(quote_spanned! {ty.span()=> const _: () = #expr; });
        }
    };
    if any_attribute {
        // Evaluating the constant ASSERTIONS of a field type makes an
        // instantiation of a generic type violating its attributes an error at
        // the field
        for (ty, static_ty) in &assertable {
            push_assert(
                ty,
                quote_spanned! {ty.span()=> <#static_ty as ::epserde::ser::SerInner>::ASSERTIONS },
            );
        }
    }
    for Assertion {
        trait_,
        constant,
        msg,
    } in assertions(ctx)
    {
        for (ty, static_ty) in &assertable {
            let msg = msg(
                &format!("field type `{}`", type_string(ty)),
                &format!("`{name_str}`"),
            );
            // The message is an argument, and not the format string, as the
            // type might contain braces
            push_assert(
                ty,
                quote_spanned! {ty.span()=> ::core::assert!(<#static_ty as #trait_>::#constant, "{}", #msg) },
            );
        }
    }
    // The layout of a zero-copy type can be checked at the definition if the
    // type has no parameters
    if ctx.attrs.no_padding && ctx.attrs.is_zero_copy && params.is_empty() {
        // All tokens are spanned at the name of the type, so that the error
        // points at it, and not at the derive; the check names the types of
        // the fields, so it must be in an implementation if they mention Self
        let msg = if is_enum {
            format!(
                "zero-copy enum `{name_str}` has padding (its tag and the fields of some variant do not fill it), so serialization copies its values to replace the padding with zeros (`#[epserde(no_padding)]`)"
            )
        } else {
            format!(
                "zero-copy type `{name_str}` has padding (its fields do not fill it), so serialization copies its values to replace the padding with zeros (`#[epserde(no_padding)]`)"
            )
        };
        let layout_padding = gen_layout_padding(ctx, &quote!(#name));
        let tag_def = match &input.data {
            Data::Enum(e) => gen_tag_def(ctx, e),
            _ => quote!(),
        };
        let check = respan(
            quote!(#tag_def assert!(!#layout_padding, #msg);),
            name.span(),
        );
        if field_types.iter().any(|ty| mentions_self(quote!(#ty))) {
            self_asserts.extend(check);
        } else {
            asserts.extend(quote_spanned! {name.span()=>
                #[allow(clippy::identity_op)]
                const _: () = { #check };
            });
        }
    }
    if !self_asserts.is_empty() {
        // The assertions are in the implementation of a local trait, evaluated
        // by a free constant; the type has no type or const parameters, and
        // its lifetime parameters are replaced by 'static
        let lifetimes = ctx.lifetime_params.iter().map(|_| quote!('static));
        let name = quote!(#name<#(#lifetimes),*>);
        asserts.extend(quote! {
            const _: () = {
                trait __Epserde__Assertions {
                    const __EPSERDE__ASSERTIONS: ();
                }
                #[allow(clippy::identity_op)]
                impl __Epserde__Assertions for #name {
                    const __EPSERDE__ASSERTIONS: () = { #self_asserts };
                }
                <#name as __Epserde__Assertions>::__EPSERDE__ASSERTIONS
            };
        });
    }

    asserts
}
