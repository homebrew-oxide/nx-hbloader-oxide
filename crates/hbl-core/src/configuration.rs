// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

use core::ops::Range;

use nx_sf::{RawHandle, ResultCode};
use nx_sys::loader::{AppletFlags, ConfigEntry, EntryFlags, EntryType};

/// How the loader introduces itself. Programs read the version, so it is the one of nx-hbloader
/// whose behavior this loader has.
pub static NOTICE: &[u8] = b"nx-hbloader v2.4.5\0\
    Do you mean to tell me that you're thinking seriously of building that way, \
    when and if you are an architect?\0";

pub const ENTRY_COUNT: usize = 13;

const LIBRARY_APPLET: u64 = 2;
const SYSTEM_APPLICATION: u64 = 4;

const CREATE_CODE_MEMORY: u32 = 0x4B;
const CONTROL_CODE_MEMORY: u32 = 0x4C;

/// "ATMOSPHR"
const ATMOSPHERE_MAGIC: u64 = 0x4154_4D4F_5350_4852;

/// Who can use the code memory objects that a program creates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeMemory {
    /// The kernel has no such objects.
    Unavailable,
    /// Only other processes.
    ForeignProcess,
    SameProcess,
}

/// What a program learns about its environment. The addresses are those of the buffers that it
/// shares with the loader.
#[derive(Clone, Debug)]
pub struct Configuration {
    pub main_thread: RawHandle,
    pub process: RawHandle,
    pub is_application: bool,
    pub heap: Range<usize>,
    pub arguments: usize,
    pub next_path: usize,
    pub next_arguments: usize,
    /// What the program before this one returned.
    pub last_result: ResultCode,
    pub code_memory: CodeMemory,
    pub random_seed: [u64; 2],
    pub user_id: usize,
    /// Major, minor and micro version, one byte each. Zero is unknown.
    pub system_version: u32,
    pub is_atmosphere: bool,
}

impl Configuration {
    /// The list for the program.
    pub fn entries(&self) -> [ConfigEntry; ENTRY_COUNT] {
        let applet_type = if self.is_application {
            [SYSTEM_APPLICATION, AppletFlags::APPLICATION_OVERRIDE.bits()]
        } else {
            [LIBRARY_APPLET, 0]
        };
        let calls = match self.code_memory {
            CodeMemory::Unavailable => !(bit(CREATE_CODE_MEMORY) | bit(CONTROL_CODE_MEMORY)),
            CodeMemory::ForeignProcess => !bit(CONTROL_CODE_MEMORY),
            CodeMemory::SameProcess => u64::MAX,
        };
        let atmosphere = if self.is_atmosphere {
            ATMOSPHERE_MAGIC
        } else {
            0
        };
        [
            entry(EntryType::MainThreadHandle, [self.main_thread.0.into(), 0]),
            entry(EntryType::ProcessHandle, [self.process.0.into(), 0]),
            entry(EntryType::AppletType, applet_type),
            ConfigEntry {
                flags: EntryFlags::IS_MANDATORY,
                ..entry(
                    EntryType::OverrideHeap,
                    [self.heap.start as u64, self.heap.len() as u64],
                )
            },
            entry(EntryType::Argv, [0, self.arguments as u64]),
            entry(
                EntryType::NextLoadPath,
                [self.next_path as u64, self.next_arguments as u64],
            ),
            entry(
                EntryType::LastLoadResult,
                [self.last_result.raw().into(), 0],
            ),
            entry(EntryType::SyscallAvailableHint, [u64::MAX, calls]),
            entry(EntryType::SyscallAvailableHint2, [u64::MAX, 0]),
            entry(EntryType::RandomSeed, self.random_seed),
            entry(EntryType::UserIdStorage, [self.user_id as u64, 0]),
            entry(
                EntryType::HosVersion,
                [self.system_version.into(), atmosphere],
            ),
            entry(
                EntryType::EndOfList,
                [
                    NOTICE.as_ptr().expose_provenance() as u64,
                    NOTICE.len() as u64,
                ],
            ),
        ]
    }
}

fn entry(kind: EntryType, value: [u64; 2]) -> ConfigEntry {
    ConfigEntry {
        key: kind as u32,
        flags: EntryFlags::empty(),
        value,
    }
}

/// The bit of a call in the second word of the hints, which starts with call 0x40.
fn bit(call: u32) -> u64 {
    1 << (call - 0x40)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIGURATION: Configuration = Configuration {
        main_thread: RawHandle(0x1234_8000),
        process: RawHandle(0xFFFF_8001),
        is_application: true,
        heap: 0x5000_0000..0x7000_0000,
        arguments: 0xA000,
        next_path: 0xB000,
        next_arguments: 0xC000,
        last_result: ResultCode::from_raw(0x8000_0001),
        code_memory: CodeMemory::SameProcess,
        random_seed: [5, 6],
        user_id: 0xD000,
        system_version: 0x13_0001,
        is_atmosphere: true,
    };

    fn raw(configuration: &Configuration) -> Vec<(u32, u32, [u64; 2])> {
        configuration
            .entries()
            .iter()
            .map(|entry| (entry.key, entry.flags.bits(), entry.value))
            .collect()
    }

    #[test]
    fn list_is_complete_and_in_order() {
        const ALL: u64 = u64::MAX;
        let notice = NOTICE.as_ptr().addr() as u64;
        let expected = [
            (1, 0, [0x1234_8000, 0]),
            (10, 0, [0xFFFF_8001, 0]),
            (7, 0, [4, 1]),
            (3, 1, [0x5000_0000, 0x2000_0000]),
            (5, 0, [0, 0xA000]),
            (2, 0, [0xB000, 0xC000]),
            (11, 0, [0x8000_0001, 0]),
            (6, 0, [ALL, ALL]),
            (17, 0, [ALL, 0]),
            (14, 0, [5, 6]),
            (15, 0, [0xD000, 0]),
            (16, 0, [0x13_0001, 0x4154_4D4F_5350_4852]),
            (0, 0, [notice, 129]),
        ];
        assert_eq!(raw(&CONFIGURATION), expected);
    }

    #[test]
    fn applets_and_other_systems() {
        let entries = raw(&Configuration {
            is_application: false,
            is_atmosphere: false,
            ..CONFIGURATION
        });
        assert_eq!(entries[2], (7, 0, [2, 0]));
        assert_eq!(entries[11], (16, 0, [0x13_0001, 0]));
    }

    #[test]
    fn hints_follow_the_kernel() {
        let hint = |code_memory| {
            raw(&Configuration {
                code_memory,
                ..CONFIGURATION
            })[7]
                .2
        };
        assert_eq!(hint(CodeMemory::ForeignProcess), [u64::MAX, !(1 << 12)]);
        assert_eq!(hint(CodeMemory::Unavailable), [u64::MAX, !(3 << 11)]);
    }

    #[test]
    fn notice_starts_with_name_and_version() {
        let mut parts = NOTICE.split(|&byte| byte == 0);
        assert_eq!(parts.next(), Some(&b"nx-hbloader v2.4.5"[..]));
        assert!(NOTICE.ends_with(b"architect?\0"));
    }
}
