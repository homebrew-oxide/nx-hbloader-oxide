// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

//! The heap of the process, and programs in it.

use core::ops::Range;
use core::ptr::{self, NonNull};
use core::slice;

use hbl_core::{CodeMemory, Failure, Image};
use nx::sf::Permission;
use nx::sf::result::KernelError;
use nx::sys::start::forward_exceptions;
use nx::sys::svc::{self, BreakReason, InfoType};
use nx::{RawHandle, detect, virtmem};

/// The heap of the process, while no program uses it.
pub struct Heap {
    address: usize,
    size: usize,
}

/// A program in the memory of the process. Its code and data are pages of the heap that the kernel
/// maps at another address, and the rest of the heap is the heap of the program.
pub struct Program {
    heap: Heap,
    address: usize,
    image: Image,
}

impl Heap {
    /// Takes the heap from the kernel. This works once.
    pub fn new(size: usize) -> Result<Self, Failure> {
        // SAFETY: the heap was empty before, so nothing is in use.
        match unsafe { svc::set_heap_size(size) } {
            Ok(address) if !address.is_null() => Ok(Self {
                address: address.expose_provenance(),
                size,
            }),
            _ => Err(Failure::Heap),
        }
    }

    fn as_ptr(&self) -> *mut u8 {
        ptr::with_exposed_provenance_mut(self.address)
    }

    pub fn memory(&mut self) -> &mut [u8] {
        // SAFETY: the kernel mapped this memory and cleared it. There is only one value of this
        // type, and none while a program uses the memory.
        unsafe { slice::from_raw_parts_mut(self.as_ptr(), self.size) }
    }

    /// Finds out who can use code memory objects.
    pub fn code_memory(&self) -> CodeMemory {
        let unknown = Err(KernelError::InvalidEnumValue.code());
        let knows = |kind| svc::info(kind, RawHandle::INVALID, 0) != unknown;
        if detect::is_mesosphere() {
            CodeMemory::SameProcess
        } else if knows(InfoType::UserExceptionContextAddress) {
            // A kernel since 5.0.0. Only a patched one lets the creator use the object.
            // SAFETY: the object is gone before anything uses this page of the heap.
            match unsafe { svc::create_code_memory(self.as_ptr(), 0x1000) } {
                Ok(memory) if svc::is_code_memory_usable_by_owner(memory.raw()) => {
                    CodeMemory::SameProcess
                }
                Ok(_) => CodeMemory::ForeignProcess,
                Err(_) => CodeMemory::Unavailable,
            }
        } else if knows(InfoType::InitialProcessIdRange) {
            // A kernel since 4.0.0, which has the objects and no such rule.
            CodeMemory::SameProcess
        } else {
            CodeMemory::Unavailable
        }
    }

    /// Maps the program that is at the start of the heap to a random address.
    pub fn map(self, image: Image, process: RawHandle) -> Result<Program, Failure> {
        let space = virtmem::lock();
        let size = image.memory_size();
        let address = space.find_code_memory(size, 0).ok_or(Failure::MapProgram)?;
        // SAFETY: the address is free, and nobody else can use it while the space is locked. The
        // kernel only accepts memory of the heap, which this function owns.
        unsafe {
            svc::map_process_code_memory(process, address as u64, self.address as u64, size as u64)
        }
        .map_err(|_| Failure::MapProgram)?;
        drop(space);

        for (range, permission, failure) in [
            (image.code(), Permission::RX, Failure::CodePermission),
            (
                image.read_only(),
                Permission::R,
                Failure::ReadOnlyPermission,
            ),
            (image.data(), Permission::RW, Failure::DataPermission),
        ] {
            let start = (address + range.start) as u64;
            // SAFETY: nothing uses the new mapping yet.
            unsafe {
                svc::set_process_memory_permission(process, start, range.len() as u64, permission)
            }
            .map_err(|_| failure)?;
        }
        Ok(Program {
            heap: self,
            address,
            image,
        })
    }
}

impl Program {
    /// Where the program starts, which is also its entry point.
    pub fn address(&self) -> usize {
        self.address
    }

    /// The memory that the program can use as heap.
    pub fn heap(&self) -> Range<usize> {
        self.heap.address + self.image.data().end..self.heap.address + self.heap.size
    }

    /// Makes everything ready for a jump to the entry point.
    pub fn announce(&self) {
        let entry = NonNull::new(ptr::with_exposed_provenance_mut(self.address));
        // SAFETY: the entry point of a program handles exceptions too. The program stays mapped
        // until `unmap`, which ends this.
        unsafe { forward_exceptions(entry) };
        self.notify_debugger(BreakReason::PostLoadDll);
    }

    /// Frees the memory of a program that has ended.
    pub fn unmap(self, process: RawHandle) -> Result<Heap, Failure> {
        // SAFETY: without an address there is nothing to uphold.
        unsafe { forward_exceptions(None) };
        self.notify_debugger(BreakReason::PreUnloadDll);
        for (range, failure) in [
            (self.image.code(), Failure::UnmapCode),
            (self.image.read_only(), Failure::UnmapReadOnly),
            (self.image.data(), Failure::UnmapData),
        ] {
            let mapped = (self.address + range.start) as u64;
            let source = (self.heap.address + range.start) as u64;
            // SAFETY: the program has ended, and nothing else uses its memory.
            unsafe { svc::unmap_process_code_memory(process, mapped, source, range.len() as u64) }
                .map_err(|_| failure)?;
        }
        self.notify_debugger(BreakReason::PostUnloadDll);
        Ok(self.heap)
    }

    fn notify_debugger(&self, reason: BreakReason) {
        svc::notify_debugger(reason, self.address, self.image.data().end);
    }
}
