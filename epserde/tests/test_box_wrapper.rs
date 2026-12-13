/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// Box<T>'s DeserType<'a> is Box<T::DeserType<'a>> (structural substitution).
// Under the default classification rule, T is a variable position inside
// Box<T>, so the derive automatically substitutes it.

use epserde::prelude::*;

#[derive(Epserde, Debug, PartialEq, Eq, Clone)]
struct BoxWrapper<T> {
    inner: Box<T>,
}

#[test]
fn test_box_wrapper() -> anyhow::Result<()> {
    let original: BoxWrapper<Vec<u32>> = BoxWrapper {
        inner: Box::new(vec![1, 2, 3]),
    };
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    unsafe { original.serialize_unchecked(&mut cursor)? };

    cursor.set_position(0);
    let full = unsafe { <BoxWrapper<Vec<u32>>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(original, full);

    let eps = unsafe { <BoxWrapper<Vec<u32>>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    let inner_slice: &[u32] = *eps.inner;
    assert_eq!(inner_slice, [1u32, 2, 3].as_slice());

    Ok(())
}
