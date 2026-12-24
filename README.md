# nx-hbloader-oxide

[![Sponsor](https://img.shields.io/badge/Sponsor-DevYukine-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/DevYukine)

nx-hbloader-oxide starts homebrew on the Nintendo Switch, a Rust rewrite of [nx-hbloader](https://github.com/switchbrew/nx-hbloader). It builds an `hbl.nsp` that takes the place of the original.

[Features](#supported-features) · [Install](#install) · [Quick start](#quick-start) · [Settings](#settings) · [Errors](#errors)

## Supported features

| Area | What is there |
|---|---|
| Programs | `.nro` files from the SD card, `hbmenu.nro` when no other is chosen |
| Chaining | A program names the next one with its arguments, and gets the result of the last one |
| Environment | The same list of entries as nx-hbloader 2.4.5, also with its name and version |
| Memory | Random address for each program, the free memory as heap, room for gameplay recording |
| Modes | In place of an applet or of an application |
| Exceptions | Passed on to the handler of the program |
| Code memory | Tells programs whether the kernel lets them generate code |

## Install

You need:

- [rustup](https://rustup.rs/). It reads `rust-toolchain.toml` and installs the nightly toolchain that the project names.
- `make`, and `elf2nso`, `npdmtool` and `build_pfs0` from [switch-tools-oxide](https://github.com/homebrew-oxide/switch-tools-oxide). devkitPro is not needed.

```sh
# The build tools, into ~/.cargo/bin
cargo install --locked --git https://github.com/homebrew-oxide/switch-tools-oxide switch-tools
```

## Quick start

```sh
# Get the loader. Cargo fetches the libraries.
git clone https://github.com/homebrew-oxide/nx-hbloader-oxide
cd nx-hbloader-oxide

# Build hbl.nsp
make
```

To use it on a console with [Atmosphère](https://github.com/Atmosphere-NX/Atmosphere):

1. Keep a copy of `atmosphere/hbl.nsp` from the SD card.
2. Replace the file with your `hbl.nsp`.
3. Put the `.nro` of a homebrew menu, such as [nx-hbmenu-oxide](https://github.com/homebrew-oxide/nx-hbmenu-oxide), at `hbmenu.nro` on the SD card.

The loader is tested in the Eden emulator, as an application and as an applet, with programs built with libnx. As an application it also ran nx-hbmenu and nx-hbmenu-oxide. It has not run on a real console. The emulator does not report exceptions to programs, so that part only ran with a simulated exception. The code for system versions before 9.0.0 is untested.

## Settings

The loader reads these values from the section `hbloader` in `atmosphere/config/system_settings.ini`. They only count when it runs in place of an applet.

| Option | Use it to |
|---|---|
| `applet_heap_size` | Set the heap size for programs |
| `applet_heap_reservation_size` | Leave this much memory free when `applet_heap_size` is zero |

## Errors

When the loader cannot go on, the console shows a code that starts with 2347. These are the ones that a file on the SD card can cause:

| Code | Meaning |
|---|---|
| 2347-0003 | The program does not exist or cannot be opened |
| 2347-0004 | The file is too short for a header |
| 2347-0005 | The file is not an `.nro` |
| 2347-0006 | A segment lies outside of the file |
| 2347-0007 | The file is cut off or does not fit into the heap |
| 2347-0018 | The program needs more memory than there is |
| 2347-0404 | The SD card cannot be read |

[`failure.rs`](crates/hbl-core/src/failure.rs) lists all of them.

## Development

```sh
cargo test
```

The tests run on your computer and cover the rules in `crates/hbl-core`. The part that needs the console is in `crates/hbl`.

## Built with

- **Rust** nightly with `build-std`, **libnx-oxide** for the system and **bytemuck**.

## Contributing

Issues are welcome, and so are changes with a test. Run `cargo test` first. Commit subjects follow [Conventional Commits](https://www.conventionalcommits.org/).

## License

[ISC](LICENSE), the license of nx-hbloader. [NOTICE](NOTICE) names the upstream version.

## Acknowledgments

The design and behavior come from [nx-hbloader](https://github.com/switchbrew/nx-hbloader) by switchbrew and its contributors.
