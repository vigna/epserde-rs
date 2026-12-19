/*
 * SPDX-FileCopyrightText: 2023 Inria
 * SPDX-FileCopyrightText: 2023 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Parsing of the `#[epserde(...)]` and `#[repr(...)]` attributes.

use quote::ToTokens;
use syn::{DeriveInput, WherePredicate, punctuated::Punctuated, token};

/// Returns true if the given field carries `#[epserde(force_full_copy)]`.
pub(crate) fn is_force_full_copy(field: &syn::Field) -> bool {
    let mut found = false;
    for attr in &field.attrs {
        if !attr.meta.path().is_ident("epserde") {
            continue;
        }
        // Parse errors are intentionally swallowed; the per-field validator
        // runs the same walk with proper error propagation.
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("force_full_copy") {
                found = true;
            }
            Ok(())
        });
    }
    found
}

/// Parsed epserde attributes.
#[derive(Default)]
pub(crate) struct EpserdeAttrs {
    /// Whether the type has `#[repr(C)]`.
    pub(crate) is_repr_c: bool,
    /// Whether `#[epserde(zero_copy)]` was specified.
    pub(crate) is_zero_copy: bool,
    /// Whether `#[epserde(deep_copy)]` was specified.
    pub(crate) is_deep_copy: bool,
    /// Whether `#[epserde(no_padding)]` was specified, which asserts that the
    /// type and the types of its fields have no padding.
    pub(crate) no_padding: bool,
    /// Whether `#[epserde(no_bit_scan)]` was specified, which asserts that
    /// checked deserialization of the type does not validate the elements of
    /// sequences of zero-copy values.
    pub(crate) no_bit_scan: bool,
    /// Whether `#[epserde(no_utf8_scan)]` was specified, which asserts that
    /// checked deserialization of the type does not validate strings.
    pub(crate) no_utf8_scan: bool,
    /// Additional where-clause predicates for the `HasDeserType`/`DeserEpsInner`
    /// impls from `#[epserde(bound(deser = "..."))]`.
    pub(crate) deser_bounds: Vec<WherePredicate>,
    /// Additional where-clause predicates for `SerInner` impl from
    /// `#[epserde(bound(ser = "..."))]`.
    pub(crate) ser_bounds: Vec<WherePredicate>,
    /// Type-parameter idents listed in `#[epserde(full_copy(...))]`. These are
    /// pinned to full-copy: removed from the `DeserType` substitution set, and
    /// kept verbatim in `DeserType<'a>`.
    pub(crate) full_copy_params: Vec<syn::Ident>,
    /// Type-parameter idents listed in `#[epserde(phantom(...))]`. These are
    /// declared phantom throughout the type and left completely untouched: no
    /// `SerType`/`DeserType` substitution and no `SerInner`/`DeserFullInner`/`DeserEpsInner`
    /// bounds.
    pub(crate) phantom_params: Vec<syn::Ident>,
    /// The path of `#[epserde(deser(...))]`, if it was specified.
    pub(crate) deser_attr: Option<syn::Path>,
    /// Whether the derive implements full-copy deserialization: always, unless
    /// `#[epserde(deser(...))]` was specified without `full`.
    pub(crate) deser_full: bool,
    /// Whether the derive implements ε-copy deserialization: always, unless
    /// `#[epserde(deser(...))]` was specified without `eps`.
    pub(crate) deser_eps: bool,
}

/// Collects the representation hints of all `repr` attributes of a type,
/// individually normalized (e.g., `align(16)`) and sorted.
///
/// The normalization guarantees that equivalent spellings such as
/// `#[repr(C, align(16))]` and `#[repr(align(16))] #[repr(C)]` yield the same
/// hints, and thus the same alignment hash.
pub(crate) fn repr_hints(attrs: &[syn::Attribute]) -> syn::Result<Vec<String>> {
    let mut hints = Vec::new();
    for attr in attrs {
        if attr.path().is_ident("repr") {
            // A repr attribute may combine several hints, as in
            // #[repr(C, align(16))]
            attr.parse_nested_meta(|meta| {
                let mut hint = meta.path.to_token_stream().to_string();
                // Append the argument of hints such as align(16) or packed(2)
                if meta.input.peek(syn::token::Paren) {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let args: proc_macro2::TokenStream = content.parse()?;
                    hint = format!("{hint}({args})");
                }
                hints.push(hint);
                Ok(())
            })?;
        }
    }
    hints.sort();
    Ok(hints)
}

/// Returns an error for the first `#[epserde(...)]` attribute in `attrs`.
///
/// Used to reject attributes in positions where they are syntactically
/// accepted (the derives register the `epserde` helper attribute, so the
/// compiler forwards them anywhere on the item) but have no effect, instead
/// of silently ignoring them.
pub(crate) fn reject_epserde_attrs(attrs: &[syn::Attribute], msg: &str) -> syn::Result<()> {
    for attr in attrs {
        if attr.meta.path().is_ident("epserde") {
            return Err(syn::Error::new_spanned(attr, msg));
        }
    }
    Ok(())
}

/// Parses the string value of a `bound(deser = "...")` or `bound(ser = "...")`
/// key into where-clause predicates, extending `out`.
fn parse_bound_predicates(
    inner: &syn::meta::ParseNestedMeta,
    out: &mut Vec<WherePredicate>,
) -> syn::Result<()> {
    let value = inner.value()?;
    let lit: syn::LitStr = value.parse()?;
    let preds = lit.parse_with(Punctuated::<WherePredicate, token::Comma>::parse_terminated)?;
    out.extend(preds);
    Ok(())
}

/// Parses the parenthesized type-parameter list of a type-level attribute such
/// as `full_copy(T, U)` or `phantom(T, U)`, extending `out` with the listed
/// identifiers.
fn parse_param_list(
    meta: &syn::meta::ParseNestedMeta,
    attr_name: &str,
    out: &mut Vec<syn::Ident>,
) -> syn::Result<()> {
    if !meta.input.peek(token::Paren) {
        return Err(meta.error(format!(
            "\"{attr_name}\" is a type-level attribute and requires a parenthesized \
             list of type parameters, e.g. #[epserde({attr_name}(T))]"
        )));
    }
    meta.parse_nested_meta(|inner| {
        if let Some(ident) = inner.path.get_ident() {
            out.push(ident.clone());
            Ok(())
        } else {
            Err(inner.error("expected a type-parameter identifier"))
        }
    })
}

/// Parses `#[epserde(...)]` attributes.
pub(crate) fn parse_epserde_attrs(input: &DeriveInput) -> syn::Result<EpserdeAttrs> {
    let mut attrs = EpserdeAttrs {
        is_repr_c: repr_hints(&input.attrs)?.iter().any(|hint| hint == "C"),
        ..Default::default()
    };

    for attr in &input.attrs {
        if attr.meta.path().is_ident("epserde") {
            attr.parse_nested_meta(|meta| {
                let flag = [
                    ("zero_copy", &mut attrs.is_zero_copy),
                    ("deep_copy", &mut attrs.is_deep_copy),
                    ("no_padding", &mut attrs.no_padding),
                    ("no_bit_scan", &mut attrs.no_bit_scan),
                    ("no_utf8_scan", &mut attrs.no_utf8_scan),
                ]
                .into_iter()
                .find(|(name, _)| meta.path.is_ident(name));
                if let Some((_, flag)) = flag {
                    *flag = true;
                    Ok(())
                } else if meta.path.is_ident("checkable") {
                    Err(meta.error(
                        "\"checkable\" does not exist in ε-serde 1.0.0: every type is serialized and deserialized safely; remove the attribute",
                    ))
                } else if meta.path.is_ident("bound") {
                    meta.parse_nested_meta(|inner| {
                        if inner.path.is_ident("deser") {
                            parse_bound_predicates(&inner, &mut attrs.deser_bounds)
                        } else if inner.path.is_ident("ser") {
                            parse_bound_predicates(&inner, &mut attrs.ser_bounds)
                        } else {
                            Err(inner.error("expected `deser` or `ser`"))
                        }
                    })
                } else if meta.path.is_ident("full_copy") {
                    parse_param_list(&meta, "full_copy", &mut attrs.full_copy_params)
                } else if meta.path.is_ident("phantom") {
                    parse_param_list(&meta, "phantom", &mut attrs.phantom_params)
                } else if meta.path.is_ident("deser") {
                    if !meta.input.peek(token::Paren) {
                        return Err(meta.error(
                            "\"deser\" requires a parenthesized list of kinds of \
                             deserialization, e.g. #[epserde(deser(eps))]",
                        ));
                    }
                    // The list is parsed by hand, as an empty list must
                    // yield the same error as an unknown kind
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let kinds = content.parse_terminated(<syn::Ident as syn::parse::Parse>::parse, token::Comma)?;
                    if kinds.is_empty() {
                        return Err(meta.error("expected \"full\" or \"eps\""));
                    }
                    for kind in kinds {
                        if kind == "full" {
                            attrs.deser_full = true;
                        } else if kind == "eps" {
                            attrs.deser_eps = true;
                        } else {
                            return Err(syn::Error::new_spanned(
                                kind,
                                "expected \"full\" or \"eps\"",
                            ));
                        }
                    }
                    attrs.deser_attr = Some(meta.path.clone());
                    Ok(())
                } else {
                    Err(meta.error(
                        "expected \"zero_copy\", \"deep_copy\", \"no_padding\", \"no_bit_scan\", \"no_utf8_scan\", \"bound\", \"full_copy\", \"phantom\", or \"deser\"",
                    ))
                }
            })?;
        }
    }

    // Without the attribute the derive implements both kinds
    if attrs.deser_attr.is_none() {
        attrs.deser_full = true;
        attrs.deser_eps = true;
    }

    if attrs.is_zero_copy && !attrs.is_repr_c {
        return Err(syn::Error::new_spanned(
            &input.ident,
            format!(
                "Type {} is declared as zero-copy, but it is not repr(C)",
                input.ident
            ),
        ));
    }
    if attrs.is_zero_copy && attrs.is_deep_copy {
        return Err(syn::Error::new_spanned(
            &input.ident,
            format!(
                "Type {} is declared as both zero-copy and deep-copy",
                input.ident
            ),
        ));
    }
    if let (true, Some(path)) = (attrs.is_zero_copy, &attrs.deser_attr) {
        return Err(syn::Error::new_spanned(
            path,
            "deser(...) cannot be used on a zero-copy type, which supports both kinds of deserialization",
        ));
    }

    Ok(attrs)
}
