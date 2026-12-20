/*
 * SPDX-FileCopyrightText: 2023 Inria
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Code shared by the tests.

/// Checks that full-copy and ε-copy deserialization return the serialized
/// value.
///
/// The first argument is a star if ε-copy deserialization returns a reference.
macro_rules! impl_test {
    ([$($star:tt)?] $ty:ty, $data:expr) => {
        {
            let mut cursor = <AlignedCursor<Aligned16>>::new();
            $data.serialize(&mut cursor)?;

            cursor.set_position(0);
            let full_copy = unsafe { <$ty>::deserialize_full_unchecked(&mut cursor)? };
            assert_eq!(full_copy, $data);

            let eps_copy = unsafe { <$ty>::deserialize_eps_unchecked(cursor.as_bytes())? };
            assert_eq!($($star)? eps_copy, $data);
        }
    };
}
