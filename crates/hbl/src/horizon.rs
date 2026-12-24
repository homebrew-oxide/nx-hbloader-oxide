// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

//! The way of the loader from one program to the next.

use core::mem::offset_of;
use core::panic::PanicInfo;

use hbl_core::{
    CodeMemory, Configuration, DEFAULT_PROGRAM, ENTRY_COUNT, Failure, HEADER_SIZE, HeapSettings,
    Image, MemoryUse, sd_card_path,
};
use nx::format::nacp::ApplicationControlProperty;
use nx::services::SystemVersion;
use nx::services::Text;
use nx::services::fs::{File, FileSystemProxy, OpenMode, ReadOption};
use nx::services::ns::{ApplicationControlData, ApplicationControlSource, Ns};
use nx::services::pm::ProcessShell;
use nx::services::set::SystemSettings;
use nx::services::sm::ServiceManager;
use nx::sf::result::KernelError;
use nx::start::{Config, StaticHeap};
use nx::sync::Mutex;
use nx::sys::OwnedHandle;
use nx::sys::loader::{ConfigEntry, EntryFlags};
use nx::sys::start::abort_with_result;
use nx::sys::svc::{self, BreakReason, InfoType};
use nx::{Horizon, RawHandle, Result, ResultCode, env, random, version};

use memory::{Heap, Program};

#[allow(unsafe_code)]
mod launch;
#[allow(unsafe_code)]
mod memory;
#[allow(unsafe_code)]
mod process;

/// The loader works in its own memory, because the heap of the process is for the programs.
static HEAP: StaticHeap<[u8; 0x4000]> = StaticHeap::new();

nx::sys::module_name!("hbl");
nx::entry!(
    main,
    Config {
        static_heap: Some(&HEAP),
        ..Config::DEFAULT
    }
);

/// The loader and its program, while the program runs.
static LOADER: Mutex<Option<(Loader, Program)>> = Mutex::new(None);
static SHARED: Mutex<Shared> = Mutex::new(Shared {
    next_path: [0; 0x200],
    next_arguments: [0; 0x800],
    arguments: [0; 0x800],
    end: [0; 2],
    user_id: [0; 2],
    entries: [ConfigEntry {
        key: 0,
        flags: EntryFlags::empty(),
        value: [0; 2],
    }; ENTRY_COUNT],
});

/// The memory that a program shares with the loader. The program gets the addresses and uses them
/// while it runs, when the loader does not hold the lock.
#[repr(C, align(16))]
struct Shared {
    /// The path and the arguments of the next program, which the running one writes. Programs do
    /// not learn the sizes but expect these.
    next_path: [u8; 0x200],
    next_arguments: [u8; 0x800],
    arguments: [u8; 0x800],
    /// Ends arguments that fill the buffer.
    end: [u64; 2],
    /// The selected user, which one program leaves for the next.
    user_id: [u64; 2],
    entries: [ConfigEntry; ENTRY_COUNT],
}

const _: () = {
    assert!(offset_of!(Shared, end) == offset_of!(Shared, arguments) + 0x800);
    assert!(offset_of!(Shared, user_id).is_multiple_of(16));
};

/// What stays the same for all programs.
struct Loader {
    file_systems: FileSystemProxy<Horizon>,
    process: OwnedHandle,
    is_application: bool,
    code_memory: CodeMemory,
}

fn main() {
    launch::save_thread_region();
    match Loader::new() {
        Ok((loader, heap)) => loader.start(heap, ResultCode::from_raw(0)),
        Err(error) => abort_with_result(error),
    }
}

/// Continues when a program has returned.
fn resume(result: ResultCode) -> ! {
    let Some((loader, program)) = LOADER.lock().take() else {
        abort_with_result(Failure::Exit.code())
    };
    match program.unmap(loader.process.raw()) {
        Ok(heap) => loader.start(heap, result),
        Err(failure) => abort_with_result(failure.code()),
    }
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    abort_with_result(Failure::Exit.code())
}

impl Loader {
    fn new() -> Result<(Self, Heap)> {
        let mut sm = ServiceManager::connect(Horizon, SystemVersion::default())
            .map_err(|_| Failure::ServiceManager)?;
        let mut settings = HeapSettings::default();
        if let Ok(system) = SystemSettings::open(&sm) {
            if let Ok(firmware) = system.firmware_version() {
                let version = SystemVersion::new(firmware.major, firmware.minor, firmware.micro)
                    .with_atmosphere(is_atmosphere());
                version::set(version);
                sm.set_version(version);
            }
            settings.applet_heap_size = setting(&system, "applet_heap_size");
            settings.applet_heap_reservation_size =
                setting(&system, "applet_heap_reservation_size");
        }
        let file_systems =
            FileSystemProxy::open_with_sessions(&sm, 1).map_err(|_| Failure::FileSystem)?;

        let is_application = is_application(&sm)?;
        let is_recorded = is_application && is_gameplay_recorded(&sm)?;
        drop(sm);

        let info = |kind| svc::info(kind, RawHandle::CURRENT_PROCESS, 0).unwrap_or(0);
        let memory = MemoryUse {
            total: info(InfoType::TotalMemorySize),
            used: info(InfoType::UsedMemorySize),
        };
        let heap_size = memory.heap_size(is_recorded, (!is_application).then_some(settings));
        let heap = Heap::new(heap_size as usize)?;
        let loader = Self {
            file_systems,
            process: process::own_handle()?,
            is_application,
            code_memory: heap.code_memory(),
        };
        Ok((loader, heap))
    }

    /// Starts the program that the last one chose.
    fn start(self, heap: Heap, last_result: ResultCode) -> ! {
        let mut shared = SHARED.lock();
        let program = match self.load(heap, &mut shared) {
            Ok(program) => program,
            Err(failure) => abort_with_result(failure.code()),
        };
        let version = version::get();
        shared.entries = Configuration {
            main_thread: env::main_thread_handle(),
            process: self.process.raw(),
            is_application: self.is_application,
            heap: program.heap(),
            arguments: (&raw mut shared.arguments).expose_provenance(),
            next_path: (&raw mut shared.next_path).expose_provenance(),
            next_arguments: (&raw mut shared.next_arguments).expose_provenance(),
            last_result,
            code_memory: self.code_memory,
            random_seed: [random::next_u64(), random::next_u64()],
            user_id: (&raw mut shared.user_id).expose_provenance(),
            system_version: version.with_atmosphere(false).raw(),
            is_atmosphere: version.is_atmosphere(),
        }
        .entries();
        let entries = shared.entries.as_ptr();
        drop(shared);

        program.announce();
        let address = program.address();
        *LOADER.lock() = Some((self, program));
        // SAFETY: the program is mapped here, and the entries stay as they are while it runs.
        #[allow(unsafe_code)]
        unsafe {
            launch::enter(entries, address)
        }
    }

    fn load(&self, mut heap: Heap, shared: &mut Shared) -> Result<Program, Failure> {
        if shared.next_path[0] == 0 {
            shared.next_path[..DEFAULT_PROGRAM.len()].copy_from_slice(DEFAULT_PROGRAM);
            shared.next_arguments[..DEFAULT_PROGRAM.len()].copy_from_slice(DEFAULT_PROGRAM);
        }
        shared.arguments = shared.next_arguments;
        svc::notify_debugger(
            BreakReason::PreLoadDll,
            shared.arguments.as_ptr().addr(),
            shared.arguments.len(),
        );

        let sd_card = self
            .file_systems
            .open_sd_card_file_system()
            .map_err(|_| Failure::MountSdCard)?;
        let file = sd_card_path(&shared.next_path)
            .and_then(|path| sd_card.open_file(OpenMode::READ, &Text(path)).ok())
            .ok_or(Failure::OpenProgram)?;
        // The default program is next, unless this one chooses another.
        shared.next_path[0] = 0;
        let image = read_program(&file, heap.memory())?;
        heap.map(image, self.process.raw())
    }
}

/// Reads the part of the file that goes into memory to the start of the heap.
fn read_program(file: &File<Horizon>, memory: &mut [u8]) -> Result<Image, Failure> {
    let read = |offset: usize, memory: &mut [u8], failure| {
        let size = file.read(offset as i64, memory, ReadOption::NONE);
        if size == Ok(memory.len() as u64) {
            Ok(())
        } else {
            Err(failure)
        }
    };
    let start = memory.first_chunk_mut().ok_or(Failure::ReadHeader)?;
    read(0, start, Failure::ReadHeader)?;
    let image = Image::new(start)?;
    let rest = memory
        .get_mut(HEADER_SIZE..image.file_size())
        .ok_or(Failure::ReadProgram)?;
    read(HEADER_SIZE, rest, Failure::ReadProgram)?;
    image.check_segments()?;
    Ok(image)
}

fn is_atmosphere() -> bool {
    let missing = KernelError::NotFound.code();
    !svc::connect_to_named_port(c"ams").is_err_and(|error| error == missing)
}

/// Reads a number from the settings of the loader. Zero is unset.
fn setting(system: &SystemSettings<Horizon>, key: &str) -> u64 {
    const SECTION: &str = "hbloader";
    const SIZE: u64 = size_of::<u64>() as u64;

    let mut value = [0; SIZE as usize];
    let is_read = system.settings_item_value_size(SECTION, key) == Ok(SIZE)
        && system.settings_item_value(SECTION, key, &mut value) == Ok(SIZE);
    if is_read {
        u64::from_le_bytes(value)
    } else {
        0
    }
}

/// Whether the loader runs in place of an application instead of an applet.
fn is_application(sm: &ServiceManager<Horizon>) -> Result<bool> {
    // Only Mesosphère and the kernel since 9.0.0 know this.
    if let Ok(flag) = svc::info(InfoType::IsApplication, RawHandle::CURRENT_PROCESS, 0) {
        return Ok(flag != 0);
    }
    let process = svc::process_id(RawHandle::CURRENT_PROCESS)?;
    let application = ProcessShell::open(sm).and_then(|shell| shell.application_process_id());
    Ok(application == Ok(process))
}

/// Whether the system records the gameplay of this application all the time, which takes memory.
fn is_gameplay_recorded(sm: &ServiceManager<Horizon>) -> Result<bool> {
    const VIDEO_CAPTURE: usize = offset_of!(ApplicationControlProperty, video_capture);
    const AUTOMATIC: u8 = 2;

    if version::get().before(4, 0, 0) {
        return Ok(false);
    }
    let program = svc::info(InfoType::ProgramId, RawHandle::CURRENT_PROCESS, 0)?;
    let mut data = [0; size_of::<ApplicationControlData>()];
    let is_read = Ns::open(sm)
        .and_then(|ns| ns.read_only_application_control_data())
        .and_then(|ns| ns.control_data(ApplicationControlSource::STORAGE, program, &mut data))
        .is_ok();
    Ok(is_read && data[VIDEO_CAPTURE] == AUTOMATIC)
}
