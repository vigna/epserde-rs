/*
 * SPDX-FileCopyrightText: 2025 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tests for the recording of the schema of the serialized data.

use anyhow::Result;
use core::ops::{Bound, ControlFlow};
use epserde::{impls::iter::SerIter, prelude::*, ser::Schema};
use std::rc::Rc;

#[derive(Epserde, Clone, Copy)]
#[repr(C)]
#[epserde(zero_copy)]
struct Padded {
    a: u8,
    b: u64,
}

#[derive(Epserde)]
struct Data<A> {
    tag: u8,
    values: A,
    name: String,
}

#[derive(Epserde)]
enum Either<A> {
    Empty,
    Tuple(u16, A),
    Named { value: A },
}

/// Checks that recording the schema does not change the serialized data, and
/// that the rows of the schema describe it entirely.
fn check(value: &impl Serialize) -> Result<Schema> {
    let mut expected = vec![];
    value.serialize(&mut expected)?;
    let mut bytes = vec![];
    let schema = value.serialize_with_schema(&mut bytes)?;
    assert_eq!(bytes, expected);

    // Each row starts where the previous one ends, or is a component of it
    let mut end = 0;
    for (i, row) in schema.0.iter().enumerate() {
        assert_eq!(row.offset, end, "{row:?}");
        let is_composed = schema
            .0
            .get(i + 1)
            .is_some_and(|next| next.offset == row.offset);
        if !is_composed {
            end += row.size;
        }
        if row.align != 0 {
            assert_eq!(row.offset % row.align, 0, "{row:?}");
        }
    }
    assert_eq!(end, bytes.len());

    assert_eq!(schema.to_csv().lines().count(), schema.0.len() + 1);
    assert_eq!(
        schema.to_csv_with_data(&bytes).lines().count(),
        schema.0.len() + 1
    );
    Ok(schema)
}

#[test]
fn test_types() -> Result<()> {
    check(&1_u8)?;
    check(&'a')?;
    check(&[1_i32; 10])?;
    check(&(1_u64, 2_u64))?;
    check(&"abc".to_string())?;
    check(&vec![1_u16, 2, 3])?;
    check(&vec![1_u16, 2, 3].into_boxed_slice())?;
    check(&vec!["a".to_string(), "bcd".to_string()])?;
    check(&vec![vec![1_u64], vec![2, 3]])?;
    check(&[[1_u32, 2], [3, 4]].as_slice())?;
    check(&Some(vec![1_u64]))?;
    check(&None::<u8>)?;
    check(&Rc::new(1_u32))?;
    check(&(1_u32..5))?;
    check(&Bound::Included(3_u64))?;
    check(&ControlFlow::<u8, u64>::Continue(3))?;
    Ok(())
}

// Serialization consumes the iterator
#[test]
fn test_iter() -> Result<()> {
    let values = [1_u64, 2, 3];
    let mut expected = vec![];
    SerIter::<u64, _>::from(values.iter()).serialize(&mut expected)?;
    let mut bytes = vec![];
    SerIter::<u64, _>::from(values.iter()).serialize_with_schema(&mut bytes)?;
    assert_eq!(bytes, expected);
    Ok(())
}

#[test]
fn test_derived() -> Result<()> {
    let padded = Padded { a: 1, b: 2 };
    check(&padded)?;
    check(&vec![padded; 3])?;
    check(&Data {
        tag: 1,
        values: vec![1_u64, 2],
        name: "abc".to_string(),
    })?;
    check(&Either::<Vec<u32>>::Empty)?;
    check(&Either::Tuple(1, vec![1_u32]))?;
    check(&Either::Named {
        value: vec![Some(1_u32)],
    })?;
    Ok(())
}

#[test]
fn test_rows() -> Result<()> {
    let schema = check(&Data {
        tag: 1,
        values: vec![1_u64, 2],
        name: "abc".to_string(),
    })?;
    let fields = schema
        .0
        .iter()
        .map(|row| (row.field.as_str(), row.size))
        .skip_while(|(field, _)| *field != "ROOT.tag")
        .filter(|(field, _)| *field != "PADDING")
        .collect::<Vec<_>>();
    let usize_size = size_of::<usize>();
    let values_size = fields[1].1;
    assert_eq!(
        fields,
        [
            ("ROOT.tag", 1),
            ("ROOT.values", values_size),
            ("ROOT.values.len", usize_size),
            ("ROOT.values.zero", 16),
            ("ROOT.name", usize_size + 3),
            ("ROOT.name.len", usize_size),
            ("ROOT.name.zero", 3),
        ]
    );
    Ok(())
}
