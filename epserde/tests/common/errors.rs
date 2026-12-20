/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

//! Recovery of the errors of ε-serde from those of the user-facing methods.

/// Replaces the error of a result with the error of type `E` it contains.
///
/// # Panics
///
/// Panics if the error does not contain an error of type `E`.
pub fn typed<T, E: core::error::Error + Send + Sync + 'static>(
    result: anyhow::Result<T>,
) -> Result<T, E> {
    result.map_err(|err| {
        err.downcast()
            .unwrap_or_else(|err| panic!("Unexpected error type: {err:?}"))
    })
}
