// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

use core::ops::Range;

use nx_format::nro::{Header, Segment, Start};

use crate::Failure;

/// The part of the file that the loader reads first.
pub const HEADER_SIZE: usize = size_of::<Start>() + size_of::<Header>();

const PAGE_SIZE: usize = 0x1000;

/// Where the parts of a program go. All ranges count from the start of the program.
#[derive(Clone, Copy, Debug)]
pub struct Image {
    header: Header,
}

impl Image {
    /// Reads the start of the file.
    pub fn new(start: &[u8; HEADER_SIZE]) -> Result<Self, Failure> {
        let header: Header = bytemuck::pod_read_unaligned(&start[size_of::<Start>()..]);
        if !header.is_valid() {
            return Err(Failure::Magic);
        }
        Ok(Self { header })
    }

    /// The size of the part of the file that goes into memory.
    pub fn file_size(&self) -> usize {
        self.header.size as usize
    }

    /// Checks that the segments are inside of the file.
    pub fn check_segments(&self) -> Result<(), Failure> {
        let size = self.file_size();
        let is_inside = |segment: &Segment| {
            let range = range(segment);
            range.start < size && range.end <= size
        };
        if self.header.segments.iter().all(is_inside) {
            Ok(())
        } else {
            Err(Failure::Segment)
        }
    }

    /// The size of the program in memory.
    pub fn memory_size(&self) -> usize {
        (self.file_size() + self.bss_size()).next_multiple_of(PAGE_SIZE)
    }

    pub fn code(&self) -> Range<usize> {
        range(&self.header.segments[0])
    }

    pub fn read_only(&self) -> Range<usize> {
        range(&self.header.segments[1])
    }

    /// The data and the memory after it that the file does not contain. The program ends with it.
    pub fn data(&self) -> Range<usize> {
        let Range { start, end } = range(&self.header.segments[2]);
        let size = end - start + self.bss_size();
        start..start + size.next_multiple_of(PAGE_SIZE)
    }

    fn bss_size(&self) -> usize {
        self.header.bss_size as usize
    }
}

fn range(segment: &Segment) -> Range<usize> {
    let start = segment.file_offset as usize;
    start..start + segment.size as usize
}

#[cfg(test)]
mod tests {
    use nx_format::nro::HEADER_MAGIC;

    use super::*;

    fn file(size: u32, segments: [(u32, u32); 3], bss_size: u32) -> [u8; HEADER_SIZE] {
        let header = Header {
            magic: HEADER_MAGIC,
            version: 0,
            size,
            flags: 0,
            segments: segments.map(|(file_offset, size)| Segment { file_offset, size }),
            bss_size,
            reserved: 0,
            build_id: [0; 0x20],
            padding: [0; 0x20],
        };
        let mut file = [0; HEADER_SIZE];
        file[0x10..].copy_from_slice(bytemuck::bytes_of(&header));
        file
    }

    fn image(size: u32, segments: [(u32, u32); 3], bss_size: u32) -> Image {
        Image::new(&file(size, segments, bss_size)).unwrap()
    }

    #[test]
    fn places_the_segments() {
        let image = image(
            0x5000,
            [(0, 0x2000), (0x2000, 0x1000), (0x3000, 0x2000)],
            0x1801,
        );
        assert_eq!(image.check_segments(), Ok(()));
        assert_eq!(image.file_size(), 0x5000);
        assert_eq!(image.memory_size(), 0x7000);
        assert_eq!(image.code(), 0..0x2000);
        assert_eq!(image.read_only(), 0x2000..0x3000);
        assert_eq!(image.data(), 0x3000..0x7000);
    }

    #[test]
    fn needs_the_magic() {
        let mut file = file(0x3000, [(0, 0x1000); 3], 0);
        file[0x10] = b'X';
        assert_eq!(Image::new(&file).unwrap_err(), Failure::Magic);
        assert_eq!(Image::new(&[0; HEADER_SIZE]).unwrap_err(), Failure::Magic);
    }

    #[test]
    fn refuses_segments_outside_of_the_file() {
        let good = (0, 0x1000);
        for bad in [
            (0x3000, 0),
            (0x2000, 0x1001),
            (0, 0x3001),
            (0x1000, u32::MAX),
            (u32::MAX, 1),
        ] {
            for index in 0..3 {
                let mut segments = [good; 3];
                segments[index] = bad;
                let image = image(0x3000, segments, 0);
                assert_eq!(image.check_segments(), Err(Failure::Segment), "{bad:x?}");
            }
        }
        // An empty segment is fine, the kernel decides about it later.
        assert_eq!(image(0x3000, [(0x2FFF, 0); 3], 0).check_segments(), Ok(()));
    }

    #[test]
    fn sizes_do_not_wrap_around() {
        let image = image(0x1000, [(0, 0x1000); 3], u32::MAX);
        assert_eq!(image.memory_size(), 0x1_0000_1000);
        assert_eq!(image.data(), 0..0x1_0000_1000);
    }
}
