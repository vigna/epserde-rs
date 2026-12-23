/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// Type-level #[epserde(full_copy(T))] pins a type parameter to full-copy
// deserialization: it is removed from the DeserType substitution set and kept
// verbatim, while SerType keeps normalizing it.
//
// The motivating example is a parameter that the derive's syntactic walk would
// classify as ε-copy (it is a replaceable parameter of an unmarked field), but
// that the enclosing field type actually holds full-copy. Here Inner holds T in
// a field marked with force_full_copy, so DeserType<'a, Inner<T>> = Inner<T>;
// without the attribute, Outer would wrongly substitute T and fail to
// type-check.

use epserde::prelude::*;

#[derive(Epserde, Debug, PartialEq)]
struct Inner<T> {
    #[epserde(force_full_copy)]
    x: T,
}

#[derive(Epserde, Debug, PartialEq)]
#[epserde(full_copy(T))]
struct Outer<T> {
    inner: Inner<T>,
}

#[test]
fn test_full_copy_param_round_trip() -> anyhow::Result<()> {
    let original = Outer {
        inner: Inner {
            x: vec![1i32, 2, 3],
        },
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    original.serialize(&mut cursor)?;

    cursor.set_position(0);
    let full = unsafe { <Outer<Vec<i32>>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(original, full);

    // Deser::Type<'a> keeps T verbatim, so the ε-copy form is also
    // Outer<Vec<i32>>.
    let eps: Outer<Vec<i32>> =
        unsafe { <Outer<Vec<i32>>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(original, eps);

    Ok(())
}

// A forced parameter T coexists with a naturally ε-copy parameter Y: only Y is
// substituted in DeserType, while T stays verbatim and Y becomes a slice.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(full_copy(T))]
struct Mixed<T, Y> {
    inner: Inner<T>,
    y: Y,
}

#[test]
fn test_full_copy_param_mixed() -> anyhow::Result<()> {
    let original = Mixed {
        inner: Inner {
            x: vec![1i32, 2, 3],
        },
        y: vec![10u32, 20, 30],
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    original.serialize(&mut cursor)?;

    cursor.set_position(0);
    let full = unsafe { <Mixed<Vec<i32>, Vec<u32>>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(original, full);

    // T stays verbatim (Vec<i32>), Y is substituted by its DeserType (&[u32]).
    let eps: Mixed<Vec<i32>, &[u32]> =
        unsafe { <Mixed<Vec<i32>, Vec<u32>>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(original.inner, eps.inner);
    assert_eq!(eps.y, [10u32, 20, 30].as_slice());

    Ok(())
}

// A forced parameter F and an ε-copy parameter G coexist in the SAME field,
// but the field type (Inner2) holds F full-copy internally, so its DeserType
// keeps F verbatim. The full-copy consistency assertion must stay silent here:
// this is the legitimate counterpart of the rejected ControlFlow<F, E> case
// (see tests/fail/full_copy_eps_in_field.rs), which the derive cannot tell
// apart syntactically.
#[derive(Epserde, Debug, PartialEq)]
struct Inner2<T, E> {
    #[epserde(force_full_copy)]
    t: T,
    e: E,
}

#[derive(Epserde, Debug, PartialEq)]
#[epserde(full_copy(F))]
struct OuterSame<F, G> {
    pair: Inner2<F, G>,
}

#[test]
fn test_full_copy_param_same_field() -> anyhow::Result<()> {
    let original = OuterSame {
        pair: Inner2 {
            t: vec![1i32, 2, 3],
            e: vec![10u32, 20, 30],
        },
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    original.serialize(&mut cursor)?;

    cursor.set_position(0);
    let full = unsafe { <OuterSame<Vec<i32>, Vec<u32>>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(original, full);

    // F (Vec<i32>) stays verbatim, G is substituted by its DeserType (&[u32]).
    let eps: OuterSame<Vec<i32>, &[u32]> =
        unsafe { <OuterSame<Vec<i32>, Vec<u32>>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(original.pair.t, eps.pair.t);
    assert_eq!(eps.pair.e, [10u32, 20, 30].as_slice());

    Ok(())
}

trait Family {
    type Member;
}

impl Family for u32 {
    type Member = u64;
}

#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
struct Three<F, G, H> {
    #[epserde(force_full_copy)]
    f: F,
    g: G,
    #[epserde(force_full_copy)]
    h: H,
}

// A pinned parameter and an associated type of an ε-copy parameter in the
// arguments of the same field
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy, full_copy(F))]
#[epserde(bound(
    ser = "E::Member: SerInner<SerType = E::Member>",
    deser = "E: for<'a> Deser<Type<'a> = E>, E::Member: DeserFullInner"
))]
struct WithMember<F, G, E: Family> {
    e: E,
    three: Three<F, G, E::Member>,
}

// The same, in the variants of an enum
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy, full_copy(F))]
#[epserde(bound(
    ser = "E::Member: SerInner<SerType = E::Member>",
    deser = "E: for<'a> Deser<Type<'a> = E>, E::Member: DeserFullInner"
))]
enum EnumWithMember<F, G, E: Family> {
    Unit,
    Named { three: Three<F, G, E::Member>, e: E },
    Unnamed(E, Three<F, G, E::Member>),
}

#[test]
fn test_full_copy_param_with_associated_type() -> anyhow::Result<()> {
    fn three() -> Three<Vec<u8>, Vec<u8>, u64> {
        Three {
            f: vec![1, 2],
            g: vec![3, 4, 5],
            h: 6,
        }
    }
    let check = |eps: &Three<Vec<u8>, &[u8], u64>| {
        assert_eq!(eps.f, vec![1, 2]);
        assert_eq!(eps.g, &[3, 4, 5]);
        assert_eq!(eps.h, 6);
    };

    type S = WithMember<Vec<u8>, Vec<u8>, u32>;
    let value: S = WithMember {
        e: 7,
        three: three(),
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    value.serialize(&mut cursor)?;
    cursor.set_position(0);
    assert_eq!(<S>::deserialize_full(&mut cursor)?, value);
    let eps = <S>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.e, 7);
    check(&eps.three);

    type E = EnumWithMember<Vec<u8>, Vec<u8>, u32>;
    for value in [
        E::Unit,
        E::Named {
            three: three(),
            e: 7,
        },
        E::Unnamed(7, three()),
    ] {
        let mut cursor = <AlignedCursor<Aligned16>>::new();
        value.serialize(&mut cursor)?;
        cursor.set_position(0);
        assert_eq!(<E>::deserialize_full(&mut cursor)?, value);
        match (<E>::deserialize_eps(cursor.as_bytes())?, value) {
            (EnumWithMember::Unit, E::Unit) => {}
            (EnumWithMember::Named { three, e }, E::Named { .. })
            | (EnumWithMember::Unnamed(e, three), E::Unnamed(..)) => {
                assert_eq!(e, 7);
                check(&three);
            }
            (eps, value) => panic!("{eps:?} deserialized from {value:?}"),
        }
    }
    Ok(())
}
