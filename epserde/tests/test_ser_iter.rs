/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Tests for SerIter, which serializes exact-size iterators as vectors.

use epserde::impls::iter::SerIter;
use epserde::prelude::*;
use epserde::ser;

#[path = "common/errors.rs"]
mod errors;
use errors::typed;

#[test]
fn test_ser_iter_zero_copy() -> anyhow::Result<()> {
    let data = [1_i32, 2, 3];
    let iter = SerIter::<i32, _>::new(data.iter());
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    iter.serialize(&mut cursor)?;

    cursor.set_position(0);
    let full = unsafe { <Vec<i32>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(full, vec![1, 2, 3]);

    let eps = unsafe { <Vec<i32>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(eps, &[1, 2, 3]);
    Ok(())
}

#[test]
fn test_ser_iter_deep_copy() -> anyhow::Result<()> {
    let data = vec!["a".to_string(), "b".to_string(), "longer".to_string()];
    let iter = SerIter::<String, _>::new(data.iter());
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    iter.serialize(&mut cursor)?;

    cursor.set_position(0);
    let full = unsafe { <Vec<String>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(full, data);

    let eps = unsafe { <Vec<String>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(eps, vec!["a", "b", "longer"]);
    Ok(())
}

/// An exact-size iterator whose reported length is off by a given delta.
struct LyingLen<I: ExactSizeIterator> {
    inner: I,
    delta: isize,
}

impl<I: ExactSizeIterator> Iterator for LyingLen<I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    // The lie must be consistent between len and size_hint, as
    // ExactSizeIterator requires.
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.inner.len().checked_add_signed(self.delta).unwrap_or(0);
        (len, Some(len))
    }
}

impl<I: ExactSizeIterator> ExactSizeIterator for LyingLen<I> {
    fn len(&self) -> usize {
        self.inner.len().checked_add_signed(self.delta).unwrap_or(0)
    }
}

#[test]
fn test_ser_iter_len_over_reported() -> anyhow::Result<()> {
    let data = [1_i32, 2, 3];
    let iter = SerIter::<i32, _>::new(LyingLen {
        inner: data.iter(),
        delta: 1,
    });
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    let err = match typed(iter.serialize(&mut cursor)) {
        Ok(_) => anyhow::bail!("serialization should have failed"),
        Err(err) => err,
    };
    match err {
        ser::Error::IteratorLengthMismatch { actual, expected } => {
            // The iterator returned three items but declared four.
            assert_eq!(actual, 3);
            assert_eq!(expected, 4);
        }
        err => anyhow::bail!("wrong error type: {:?}", err),
    }
    Ok(())
}

#[test]
fn test_ser_iter_len_under_reported() -> anyhow::Result<()> {
    let data = [1_i32, 2, 3];
    let iter = SerIter::<i32, _>::new(LyingLen {
        inner: data.iter(),
        delta: -1,
    });
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    let err = match typed(iter.serialize(&mut cursor)) {
        Ok(_) => anyhow::bail!("serialization should have failed"),
        Err(err) => err,
    };
    match err {
        ser::Error::IteratorLengthMismatch { actual, expected } => {
            // The iterator declared two items; the reported actual count is a
            // lower bound, as serialization stops writing at the declared
            // length.
            assert_eq!(actual, 3);
            assert_eq!(expected, 2);
        }
        err => anyhow::bail!("wrong error type: {:?}", err),
    }
    Ok(())
}

// A length mismatch is reported in both directions, also for an element type
// with invalid bit patterns
#[test]
fn test_ser_iter_len_mismatch_bool() -> anyhow::Result<()> {
    let data = [true, false, true];
    // Pairs of the error in the declared length and the declared length
    for (delta, declared) in [(-1, 2), (1, 4)] {
        let iter = SerIter::<bool, _>::new(LyingLen {
            inner: data.iter(),
            delta,
        });
        let mut cursor = <AlignedCursor<Aligned16>>::new();
        match typed(iter.serialize(&mut cursor)) {
            Err(ser::Error::IteratorLengthMismatch { expected, .. }) => {
                assert_eq!(expected, declared);
            }
            res => anyhow::bail!("wrong result: {:?}", res),
        }
    }
    Ok(())
}

#[test]
fn test_ser_iter_serialized_twice() -> anyhow::Result<()> {
    let data = [1_i32, 2, 3];
    let iter = SerIter::<i32, _>::new(data.iter());
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    iter.serialize(&mut cursor)?;

    // Serialization consumes the wrapped iterator: a second serialization
    // fails, and writes nothing beyond the header
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    match typed(iter.serialize(&mut cursor)) {
        Err(ser::Error::IteratorConsumed) => {}
        res => anyhow::bail!("wrong result: {:?}", res),
    }

    // The same happens for a SerIter in a field, also when the elements
    // are deep-copy
    #[derive(Epserde)]
    struct Data<A> {
        a: A,
    }
    let data = ["a".to_string(), "b".to_string()];
    let data = Data {
        a: SerIter::<String, _>::new(data.iter()),
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    data.serialize(&mut cursor)?;
    cursor.set_position(0);
    let full = <Data<Vec<String>>>::deserialize_full(&mut cursor)?;
    assert_eq!(full.a, ["a", "b"]);
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    match typed(data.serialize(&mut cursor)) {
        Err(ser::Error::IteratorConsumed) => {}
        res => anyhow::bail!("wrong result: {:?}", res),
    }
    Ok(())
}

#[test]
fn test_ser_iter_empty() -> anyhow::Result<()> {
    // An empty iterator is serialized as an empty sequence
    let iter = SerIter::<i32, _>::new(core::iter::empty::<&i32>());
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    iter.serialize(&mut cursor)?;
    cursor.set_position(0);
    assert_eq!(
        <Vec<i32>>::deserialize_full(&mut cursor)?,
        Vec::<i32>::new()
    );
    Ok(())
}

#[test]
fn test_ser_iter_debug() {
    let data = [1_i32, 2];
    let iter = SerIter::<i32, _>::new(data.iter());
    assert_eq!(format!("{iter:?}"), "SerIter(Iter([1, 2]))");
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    let _ = iter.serialize(&mut cursor);
    assert_eq!(format!("{iter:?}"), "SerIter(<consumed>)");
}
