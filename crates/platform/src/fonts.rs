//! Resolve a missing scalar to an installed outline font. The caller caches
//! results and keeps the file bytes alive for its own shaping library.
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

/// The system takes milliseconds for a new character. All threads share the answers, so the
/// window has the one that the layout of the page asked for before.
pub fn system_font(ch: char) -> Option<(PathBuf, u32)> {
    static KNOWN: Mutex<BTreeMap<char, Option<(PathBuf, u32)>>> = Mutex::new(BTreeMap::new());
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).entry(ch).or_insert_with(|| lookup(ch)).clone()
}
fn lookup(ch: char) -> Option<(PathBuf, u32)> {
    #[cfg(target_os = "macos")]
    return mac::lookup(ch);
    #[cfg(windows)]
    return win::lookup(ch);
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = ch;
        None
    }
}

#[test]
#[cfg(any(target_os = "macos", windows))]
fn resolves_installed_face() {
    let (path, _) = system_font('Ж').expect("system Cyrillic font");
    assert!(path.is_file());
}
