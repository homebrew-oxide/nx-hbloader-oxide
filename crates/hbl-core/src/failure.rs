// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

use nx_sf::ResultCode;
use nx_sf::result::Module;

/// Why the loader gives up. The numbers are the descriptions of the result codes that the console
/// shows, as in 2347-0003.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Failure {
    /// The service manager does not answer.
    ServiceManager = 1,
    /// The file system service does not answer.
    FileSystem = 2,
    /// The program does not exist or cannot be opened.
    OpenProgram = 3,
    /// The file ends before the end of the header.
    ReadHeader = 4,
    /// The file is not an NRO.
    Magic = 5,
    /// A segment lies outside of the file.
    Segment = 6,
    /// The file is shorter than its header says, or does not fit into the heap.
    ReadProgram = 7,
    Heap = 9,
    CreateThread = 10,
    CreateSession = 12,
    StartThread = 13,
    /// The own process handle did not arrive.
    ReceiveProcess = 15,
    /// The message with the own process handle has no handle.
    NoProcess = 17,
    MapProgram = 18,
    CodePermission = 19,
    ReadOnlyPermission = 20,
    DataPermission = 21,
    UnmapCode = 24,
    UnmapReadOnly = 25,
    UnmapData = 26,
    /// The loader itself ended, which never happens.
    Exit = 39,
    MountSdCard = 404,
}

impl Failure {
    pub const fn code(self) -> ResultCode {
        ResultCode::new(Module::HomebrewLoader as u32, self as u32)
    }
}

impl From<Failure> for ResultCode {
    fn from(failure: Failure) -> Self {
        failure.code()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_those_of_the_loader() {
        let code = Failure::OpenProgram.code();
        assert_eq!((code.module(), code.description()), (347, 3));
        assert_eq!(ResultCode::from(Failure::MountSdCard).raw(), 0x3_295B);
    }
}
