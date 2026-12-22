/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tests for the bounds of derived types, written in the list of the parameters
//! or in a where clause.

use epserde::prelude::*;
use std::fmt::Debug;
use std::marker::PhantomData;

/// Serializes a value, and checks that full-copy deserialization returns it;
/// returns the serialized data.
fn check_full<T>(value: &T) -> anyhow::Result<AlignedCursor<Aligned16>>
where
    T: Serialize + DeserializeFull + PartialEq + Debug,
{
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    value.serialize(&mut cursor)?;
    cursor.set_position(0);
    assert_eq!(T::deserialize_full(&mut cursor)?, *value);
    Ok(cursor)
}

#[derive(Epserde, Debug, PartialEq)]
struct Where<T>
where
    T: AsRef<[u8]>,
{
    t: T,
}

#[test]
fn test_where_clause() -> anyhow::Result<()> {
    let cursor = check_full(&Where { t: vec![1, 2, 3] })?;
    let eps: Where<&[u8]> = <Where<Vec<u8>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.t, [1, 2, 3]);
    Ok(())
}

#[derive(Epserde, Debug, PartialEq)]
enum WhereEnum<T, const N: usize>
where
    T: Clone,
    [u16; N]: Sized,
{
    Unnamed(T),
    Named { a: [u16; N] },
}

#[test]
fn test_where_clause_enum() -> anyhow::Result<()> {
    type E = WhereEnum<Vec<u8>, 2>;
    let cursor = check_full(&E::Unnamed(vec![4]))?;
    let eps = <E>::deserialize_eps(cursor.as_bytes())?;
    assert!(matches!(eps, WhereEnum::Unnamed([4])));
    let cursor = check_full(&E::Named { a: [5, 6] })?;
    let eps = <E>::deserialize_eps(cursor.as_bytes())?;
    assert!(matches!(eps, WhereEnum::Named { a: [5, 6] }));
    Ok(())
}

#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy)]
struct WhereZero<T>
where
    T: ZeroCopy,
{
    t: T,
}

#[derive(Epserde, Debug, Clone, Copy, PartialEq)]
#[repr(C)]
#[epserde(zero_copy)]
enum WhereZeroEnum<T>
where
    T: ZeroCopy,
{
    None,
    Some(T),
}

#[test]
fn test_where_clause_zero_copy() -> anyhow::Result<()> {
    let value = WhereZero { t: 5_u32 };
    let cursor = check_full(&value)?;
    assert_eq!(
        <WhereZero<u32>>::deserialize_eps(cursor.as_bytes())?,
        &value
    );
    let value = [WhereZeroEnum::Some(true), WhereZeroEnum::None];
    let cursor = check_full(&value)?;
    assert_eq!(
        <[WhereZeroEnum<bool>; 2]>::deserialize_eps(cursor.as_bytes())?,
        &value
    );
    Ok(())
}

/// The bound required on the elements of a sequence can be in the where clause.
#[derive(Epserde, Debug, PartialEq)]
struct WhereDeep<T>
where
    T: DeepCopy,
{
    v: Vec<T>,
}

#[test]
fn test_where_clause_deep_copy() -> anyhow::Result<()> {
    let cursor = check_full(&WhereDeep {
        v: vec![vec![1_u8], vec![2, 3]],
    })?;
    let eps: WhereDeep<&[u8]> = <WhereDeep<Vec<u8>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.v, [&[1][..], &[2, 3]]);
    Ok(())
}

#[derive(Epserde, Debug, PartialEq)]
struct WhereLifetimes<'a, 'b, T>
where
    'a: 'b,
    T: ZeroCopy + 'a,
{
    x: &'a [T],
    y: &'b str,
}

#[test]
fn test_where_clause_lifetimes() -> anyhow::Result<()> {
    let value = WhereLifetimes {
        x: &[1_u16, 2],
        y: "ab",
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    value.serialize(&mut cursor)?;
    assert_eq!(
        <WhereLifetimes<u16>>::deserialize_eps(cursor.as_bytes())?,
        value
    );
    Ok(())
}

trait Tr {
    type Assoc;
}

impl Tr for u32 {
    type Assoc = u64;
}

/// A predicate on an associated type names the trait.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
struct WhereAssoc<T>
where
    T: Tr,
    <T as Tr>::Assoc: Clone,
{
    t: T,
}

#[test]
fn test_where_clause_assoc() -> anyhow::Result<()> {
    let value = WhereAssoc { t: 1 };
    let cursor = check_full(&value)?;
    assert_eq!(
        <WhereAssoc<u32>>::deserialize_eps(cursor.as_bytes())?,
        value
    );
    Ok(())
}

/// A relaxed bound is not copied to the implementations.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
struct WhereRelaxed<T>
where
    T: ?Sized,
{
    n: u32,
    t: PhantomData<T>,
}

#[test]
fn test_where_clause_relaxed() -> anyhow::Result<()> {
    check_full(&WhereRelaxed::<u8> {
        n: 1,
        t: PhantomData,
    })?;
    Ok(())
}

/// A type that can be compared with the types containing the same data.
#[derive(Epserde, Debug, PartialEq)]
struct OtherParam<U, T: PartialEq<U>> {
    u: U,
    t: T,
}

/// The same, with the two parameters in the predicate.
#[derive(Epserde, Debug, PartialEq)]
struct OtherParamWhere<U, T>
where
    (T, U): PartialEq<(T, U)>,
    T: PartialEq<U>,
{
    u: U,
    t: T,
}

#[test]
fn test_bound_with_other_param() -> anyhow::Result<()> {
    let v = || vec![1_u8, 2];
    let cursor = check_full(&OtherParam { u: v(), t: v() })?;
    let eps = <OtherParam<Vec<u8>, Vec<u8>>>::deserialize_eps(cursor.as_bytes())?;
    assert!(eps.t == eps.u);
    let cursor = check_full(&OtherParamWhere { u: v(), t: v() })?;
    let eps = <OtherParamWhere<Vec<u8>, Vec<u8>>>::deserialize_eps(cursor.as_bytes())?;
    assert!(eps.t == eps.u);
    Ok(())
}

trait Contains<Q> {
    fn contains_item(&self, q: Q) -> bool;
}

impl<T: AsRef<[u8]>> Contains<&u8> for T {
    fn contains_item(&self, q: &u8) -> bool {
        self.as_ref().contains(q)
    }
}

/// Bounds with their own lifetimes, also together with other bounds.
#[derive(Epserde, Debug, PartialEq)]
struct HigherRanked<F: Clone + for<'b> Contains<&'b u8>> {
    f: F,
}

#[derive(Epserde, Debug, PartialEq)]
struct HigherRankedWhere<F, G>
where
    F: for<'b> Contains<&'b u8>,
    for<'c> G: Contains<&'c u8> + PartialEq<G>,
{
    f: F,
    g: G,
}

#[test]
fn test_higher_ranked_bounds() -> anyhow::Result<()> {
    let cursor = check_full(&HigherRanked { f: vec![1_u8, 2] })?;
    let eps = <HigherRanked<Vec<u8>>>::deserialize_eps(cursor.as_bytes())?;
    assert!(eps.f.contains_item(&2));
    let cursor = check_full(&HigherRankedWhere {
        f: vec![1_u8, 2],
        g: vec![3_u8],
    })?;
    let eps = <HigherRankedWhere<Vec<u8>, Vec<u8>>>::deserialize_eps(cursor.as_bytes())?;
    assert!(eps.f.contains_item(&2) && eps.g.contains_item(&3));
    Ok(())
}

/// A type whose implementation of SerInner has an additional bound.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(bound(ser = "T: Debug"))]
struct WithSerBound<T> {
    t: T,
    v: Vec<u8>,
}

#[derive(Epserde, Debug, PartialEq)]
struct Outer<T> {
    inner: WithSerBound<T>,
}

#[test]
fn test_bound_of_field_type() -> anyhow::Result<()> {
    let cursor = check_full(&Outer {
        inner: WithSerBound {
            t: vec![1_u16],
            v: vec![2],
        },
    })?;
    let eps = <Outer<Vec<u16>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.inner.t, [1]);
    assert_eq!(eps.inner.v, [2]);
    Ok(())
}

/// With deser(full) the elements of a sequence can be zero-copy or deep-copy.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deser(full))]
struct FullSeq<T> {
    v: Vec<T>,
}

#[test]
fn test_full_seq() -> anyhow::Result<()> {
    check_full(&FullSeq { v: vec![1_u32, 2] })?;
    check_full(&FullSeq {
        v: vec![vec![1_u32, 2], vec![]],
    })?;
    Ok(())
}

/// A parameter that is both full-copy and ε-copy, so its deserialization type
/// must be the parameter itself; the bound is in the list of the parameters.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
struct FixedPoint<X: for<'a> Deser<Type<'a> = X>> {
    #[epserde(force_full_copy)]
    full: X,
    eps: X,
}

/// The same, with the bound in the where clause, and with a binding of another
/// trait mentioning the parameter.
#[derive(Epserde, Debug, PartialEq)]
struct FixedPointWhere<X, I>
where
    X: Clone + for<'a> Deser<Type<'a> = X>,
    I: IntoIterator<Item = X> + for<'a> Deser<Type<'a> = I>,
{
    #[epserde(force_full_copy)]
    full: X,
    eps: X,
    iter: I,
}

/// The same, in the variants of an enum.
#[derive(Epserde, Debug, PartialEq)]
#[epserde(deep_copy)]
enum FixedPointEnum<X: for<'a> Deser<Type<'a> = X>> {
    Full(#[epserde(force_full_copy)] X),
    Eps { eps: X },
}

#[test]
fn test_fixed_point_bound() -> anyhow::Result<()> {
    let cursor = check_full(&FixedPoint {
        full: 1_u32,
        eps: 2,
    })?;
    let eps: FixedPoint<u32> = <FixedPoint<u32>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps, FixedPoint { full: 1, eps: 2 });

    let value = FixedPointWhere {
        full: 1_u32,
        eps: 2,
        iter: Some(3),
    };
    let cursor = check_full(&value)?;
    let eps: FixedPointWhere<u32, Option<u32>> =
        <FixedPointWhere<u32, Option<u32>>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps, value);

    for value in [FixedPointEnum::Full(1_u32), FixedPointEnum::Eps { eps: 2 }] {
        let cursor = check_full(&value)?;
        let eps: FixedPointEnum<u32> = <FixedPointEnum<u32>>::deserialize_eps(cursor.as_bytes())?;
        assert_eq!(eps, value);
    }
    Ok(())
}

/// A trait with a type argument that has an associated-type binding.
trait Accepts<I: ?Sized> {}

impl Accepts<dyn Iterator<Item = u8>> for Vec<u8> {}
impl Accepts<dyn Iterator<Item = u8>> for Box<[u8]> {}
impl Accepts<dyn Iterator<Item = u8>> for &[u8] {}

/// A binding inside an argument of the trait of a bound is not a binding of
/// the bound, so the bound is required of the deserialization types.
#[derive(Epserde, Debug, PartialEq)]
struct NestedBinding<T: Accepts<dyn Iterator<Item = U>>, U> {
    t: T,
    u: U,
}

#[test]
fn test_nested_binding() -> anyhow::Result<()> {
    let cursor = check_full(&NestedBinding {
        t: vec![1_u8, 2],
        u: 3_u8,
    })?;
    let eps: NestedBinding<&[u8], u8> =
        <NestedBinding<Vec<u8>, u8>>::deserialize_eps(cursor.as_bytes())?;
    assert_eq!(eps.t, [1, 2]);
    assert_eq!(eps.u, 3);
    Ok(())
}

/// Types whose bounds, also with other parameters, are combined with the
/// attributes; it is sufficient that they compile.
#[allow(dead_code)]
mod combinations {
    use super::*;

    #[derive(Epserde)]
    struct Binding<T, U>
    where
        T: IntoIterator<Item = U>,
    {
        t: T,
        u: PhantomData<U>,
    }

    /// The return type of a function trait is an associated-type binding.
    #[derive(Epserde)]
    struct ReturnType<F: Fn(U) -> U, U: for<'a> Deser<Type<'a> = U>> {
        f: PhantomData<F>,
        u: U,
    }

    #[derive(Epserde)]
    struct OnReference<T>
    where
        for<'a> &'a T: IntoIterator,
    {
        t: T,
    }

    #[derive(Epserde)]
    #[epserde(full_copy(T))]
    struct FullCopy<T, U>
    where
        T: PartialEq<U>,
        U: Clone,
    {
        t: Vec<T>,
        u: U,
    }

    #[derive(Epserde)]
    #[epserde(phantom(T))]
    struct Phantom<T, U>
    where
        T: ?Sized + PartialEq<U>,
    {
        t: PhantomData<T>,
        u: U,
    }

    #[derive(Epserde)]
    struct ForceFullCopy<T, U>
    where
        T: PartialEq<U>,
    {
        #[epserde(force_full_copy)]
        t: T,
        u: U,
    }

    #[derive(Epserde)]
    #[epserde(deser(full))]
    struct DeserFull<T, U>
    where
        T: PartialEq<U>,
    {
        t: T,
        u: U,
    }

    #[derive(Epserde)]
    #[epserde(deser(eps))]
    struct DeserEps<T, U>
    where
        T: PartialEq<U>,
    {
        t: T,
        u: U,
    }

    #[derive(Epserde)]
    struct Tuple<T>(T, u8)
    where
        T: Clone + 'static;

    #[derive(epserde::TypeInfo)]
    struct OnlyTypeInfo<T>
    where
        T: Clone,
    {
        t: T,
        s: String,
    }
}
