/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! The prelude does not export generic names, such as Zero and Deep, that
//! would be ambiguous with those of other glob imports (e.g., the trait Zero
//! of num-traits).

use epserde::prelude::*;
use other::*;

mod other {
    pub trait Zero {
        fn zero() -> Self;
    }

    impl Zero for u32 {
        fn zero() -> Self {
            0
        }
    }

    pub struct Deep(pub u32);
}

fn zero<T: Zero>() -> T {
    T::zero()
}

#[test]
fn test_prelude_names() -> anyhow::Result<()> {
    assert_eq!(zero::<u32>(), 0);
    let deep = Deep(1);
    // The prelude still provides what is needed to serialize and deserialize
    let mut cursor = <AlignedCursor<Aligned16>>::new();
    vec![deep.0].serialize(&mut cursor)?;
    cursor.set_position(0);
    assert_eq!(<Vec<u32>>::deserialize_full(&mut cursor)?, [1]);
    Ok(())
}
