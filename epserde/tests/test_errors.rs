/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! The user-facing methods return an [`anyhow::Error`], which contains a stack
//! trace, and from which the error of ε-serde can be recovered.

use anyhow::Result;
use epserde::prelude::*;

type Data = Vec<Vec<u64>>;

/// Checks that a result contains the given error of deserialization.
macro_rules! assert_deser_err {
    ($result:expr, $pattern:pat) => {{
        let result: Result<_> = $result;
        let Err(err) = result else {
            panic!("Expected an error");
        };
        assert!(
            matches!(err.downcast_ref::<deser::Error>(), Some($pattern)),
            "{err:?}"
        );
    }};
}

/// Returns serialized data without the last byte.
fn truncated() -> Result<Vec<u8>> {
    let data: Data = vec![vec![1, 2], vec![3]];
    let mut bytes = vec![];
    data.serialize(&mut bytes)?;
    bytes.pop();
    Ok(bytes)
}

#[test]
fn test_deser() -> Result<()> {
    let bytes = truncated()?;
    let len = bytes.len();
    let cursor = <AlignedCursor>::from_slice(&bytes);

    assert_deser_err!(
        Data::deserialize_full(&mut bytes.as_slice()),
        deser::Error::ReadError
    );
    assert_deser_err!(
        Data::deserialize_eps(cursor.as_bytes()),
        deser::Error::ReadError
    );
    assert_deser_err!(
        Data::read_mem(&mut bytes.as_slice(), len),
        deser::Error::ReadError
    );
    // SAFETY: in unchecked mode a truncated input yields an error, too, and the
    // remaining data comes from a serialization
    unsafe {
        assert_deser_err!(
            Data::deserialize_full_unchecked(&mut bytes.as_slice()),
            deser::Error::ReadError
        );
        assert_deser_err!(
            Data::deserialize_eps_unchecked(cursor.as_bytes()),
            deser::Error::ReadError
        );
        assert_deser_err!(
            Data::read_mem_unchecked(&mut bytes.as_slice(), len),
            deser::Error::ReadError
        );
    }
    Ok(())
}

#[cfg(feature = "std")]
#[test]
fn test_files() {
    let path = std::env::temp_dir()
        .join(format!("epserde_test_errors_{}", std::process::id()))
        .join("missing");
    assert_deser_err!(Data::load_full(&path), deser::Error::FileOpenError { .. });
    assert_deser_err!(Data::load_mem(&path), deser::Error::FileOpenError { .. });
    #[cfg(feature = "mmap")]
    assert_deser_err!(
        Data::load_mmap(&path, Flags::empty()),
        deser::Error::FileOpenError { .. }
    );

    let result: Result<usize> = Data::new().store(&path);
    let err = result.unwrap_err();
    assert!(matches!(
        err.downcast_ref::<ser::Error>(),
        Some(ser::Error::FileOpenError { .. })
    ));
}

/// The errors opening a file contain its path, which is in their message.
#[cfg(feature = "std")]
#[test]
fn test_file_errors_name_the_file() {
    let path = std::env::temp_dir()
        .join(format!("epserde_test_errors_path_{}", std::process::id()))
        .join("missing");

    let err = Data::load_full(&path).unwrap_err();
    match err.downcast_ref::<deser::Error>() {
        Some(deser::Error::FileOpenError {
            path: error_path,
            source,
        }) => {
            assert_eq!(error_path, &path);
            assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
        }
        _ => panic!("{err:?}"),
    }
    assert!(
        err.to_string().contains(&path.display().to_string()),
        "{err}"
    );

    let err = Data::new().store(&path).unwrap_err();
    match err.downcast_ref::<ser::Error>() {
        Some(ser::Error::FileOpenError {
            path: error_path, ..
        }) => assert_eq!(error_path, &path),
        _ => panic!("{err:?}"),
    }
    assert!(
        err.to_string().contains(&path.display().to_string()),
        "{err}"
    );
}

#[test]
fn test_ser() {
    // An exhausted range cannot be serialized
    let mut range = u64::MAX..=u64::MAX;
    range.next();
    let mut bytes = vec![];

    let result: Result<usize> = range.serialize(&mut bytes);
    assert!(matches!(
        result.unwrap_err().downcast_ref::<ser::Error>(),
        Some(ser::Error::ExhaustedRange)
    ));
    #[cfg(feature = "schema")]
    {
        let result: Result<ser::Schema> = range.serialize_with_schema(&mut bytes);
        assert!(matches!(
            result.unwrap_err().downcast_ref::<ser::Error>(),
            Some(ser::Error::ExhaustedRange)
        ));
    }
}
