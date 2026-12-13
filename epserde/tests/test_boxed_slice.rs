/*
 * SPDX-FileCopyrightText: 2023 Inria
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use anyhow::Result;
use epserde::prelude::*;

#[derive(Epserde, Debug, PartialEq, Eq, Clone)]
struct Data<A: PartialEq = usize, const Q: usize = 3> {
    a: A,
    b: [i32; Q],
}

#[test]
fn test_boxed_slices() -> Result<()> {
    let a = vec![1, 2, 3, 4].into_boxed_slice();
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    unsafe { a.serialize_unchecked(&mut cursor)? };

    cursor.set_position(0);
    let b = unsafe { Box::<[i32]>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(a, b);
    cursor.set_position(0);
    let _ = unsafe { Vec::<i32>::deserialize_full_unchecked(&mut cursor)? };

    let b = unsafe { Box::<[i32]>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(b, a.as_ref());
    let _ = unsafe { Vec::<i32>::deserialize_eps_unchecked(cursor.as_bytes())? };

    cursor.set_position(0);
    let d = Data {
        a: vec![0, 1, 2, 3].into_boxed_slice(),
        b: [1, 2, 3],
    };
    unsafe { d.serialize_unchecked(&mut cursor)? };

    cursor.set_position(0);
    let e = unsafe { Data::<Box<[i32]>>::deserialize_full_unchecked(&mut cursor)? };
    assert_eq!(&e, &d);

    cursor.set_position(0);
    let _ = unsafe { Data::<Vec<i32>>::deserialize_full_unchecked(&mut cursor)? };

    cursor.set_position(0);
    let d = Data { a, b: [1, 2, 3] };
    unsafe { d.serialize_unchecked(&mut cursor)? };

    cursor.set_position(0);
    let e = unsafe { Data::<Box<[i32]>>::deserialize_eps_unchecked(cursor.as_bytes())? };
    assert_eq!(e.a, d.a.as_ref());
    let _ = unsafe { Data::<Vec<i32>>::deserialize_eps_unchecked(cursor.as_bytes())? };

    Ok(())
}
