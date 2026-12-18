/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

use epserde::prelude::*;

// Owned has a deserialization type, but it cannot be deserialized

fn main() {
    let _ = <epserde::deser::Owned<Vec<u8>>>::deserialize_eps_checked(&[]);
}
