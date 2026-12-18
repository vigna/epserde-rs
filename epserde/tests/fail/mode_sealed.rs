/*
 * SPDX-FileCopyrightText: 2026 Sebastiano Vigna
 *
 * SPDX-License-Identifier: Apache-2.0 OR MIT
 */

// The modes of a backend are those of ε-serde

use epserde::deser::Mode;

struct Lax;

impl Mode for Lax {
    const CHECKED: bool = false;
}

fn main() {}
