// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

/// The program that starts when none was chosen, with a zero at the end.
pub const DEFAULT_PROGRAM: &[u8] = b"sdmc:/hbmenu.nro\0";

/// The size of a path for the file system service, with a zero at the end.
const PATH_SIZE: usize = 0x301;

/// Turns a path such as `sdmc:/hbmenu.nro` into a path on the SD card.
///
/// The text ends at the first zero. A path without a device is on the SD card too, and every path
/// starts at the root. Returns `None` for other devices, for text that is not UTF-8, for a second
/// colon, and for text that has no end.
pub fn sd_card_path(text: &[u8]) -> Option<[u8; PATH_SIZE]> {
    let end = text.iter().position(|&byte| byte == 0)?;
    let text = str::from_utf8(&text[..end]).ok()?;
    let path = match text.split_once(':') {
        Some(("sdmc", path)) => path,
        Some(_) => return None,
        None => text,
    };
    if path.contains(':') {
        return None;
    }
    let path = path.strip_prefix('/').unwrap_or(path);
    let mut absolute = [0; PATH_SIZE];
    absolute[0] = b'/';
    // The last byte stays zero.
    absolute[1..PATH_SIZE - 1]
        .get_mut(..path.len())?
        .copy_from_slice(path.as_bytes());
    Some(absolute)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(text: &str) -> Option<String> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.extend(b"\0sdmc:/other");
        let path = sd_card_path(&bytes)?;
        let end = path.iter().position(|&byte| byte == 0).unwrap();
        Some(String::from_utf8(path[..end].to_vec()).unwrap())
    }

    #[test]
    fn finds_the_default_program() {
        let path = sd_card_path(DEFAULT_PROGRAM).unwrap();
        assert!(path.starts_with(b"/hbmenu.nro\0"));
    }

    #[test]
    fn paths_start_at_the_root_of_the_sd_card() {
        for (text, path) in [
            ("sdmc:/switch/a b/ä.nro", "/switch/a b/ä.nro"),
            ("sdmc:switch/a.nro", "/switch/a.nro"),
            ("/switch/a.nro", "/switch/a.nro"),
            ("switch/a.nro", "/switch/a.nro"),
        ] {
            assert_eq!(resolve(text).as_deref(), Some(path), "{text}");
        }
    }

    #[test]
    fn refuses_other_devices_and_bad_text() {
        for text in [
            "romfs:/a.nro",
            ":/a.nro",
            "sdmc:/a:b",
            "sdmcx:/a",
            "sdmc12:/a",
        ] {
            assert_eq!(resolve(text), None, "{text}");
        }
        assert_eq!(sd_card_path(b"sdmc:/\xFF.nro\0"), None);
        assert_eq!(sd_card_path(b"sdmc:/a.nro"), None);
    }

    #[test]
    fn long_paths_keep_their_end() {
        let longest = "a".repeat(PATH_SIZE - 2);
        assert_eq!(resolve(&longest), Some(format!("/{longest}")));
        assert_eq!(resolve(&(longest + "a")), None);
    }
}
