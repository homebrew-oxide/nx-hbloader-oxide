// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

//! The rules of the homebrew loader that do not need a console: what it accepts, where a program
//! goes in memory, and what the program learns about its environment.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod configuration;
mod failure;
mod heap;
mod image;
mod path;

pub use configuration::{CodeMemory, Configuration, ENTRY_COUNT, NOTICE};
pub use failure::Failure;
pub use heap::{HeapSettings, MemoryUse};
pub use image::{HEADER_SIZE, Image};
pub use path::{DEFAULT_PROGRAM, sd_card_path};
