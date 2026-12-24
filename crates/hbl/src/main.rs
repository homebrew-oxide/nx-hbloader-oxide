// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

//! Starts homebrew on the Nintendo Switch.

#![cfg_attr(target_os = "horizon", no_std, no_main)]
#![deny(unsafe_code)]

#[cfg(target_os = "horizon")]
mod horizon;

#[cfg(not(target_os = "horizon"))]
fn main() {
    eprintln!("The loader only runs on Horizon.");
}
