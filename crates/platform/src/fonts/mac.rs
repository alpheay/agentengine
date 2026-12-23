use std::{
    ffi::{CStr, OsStr, c_void},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr,
};

type Ref = *const c_void;
#[repr(C)]
struct Range {
    location: isize,
    length: isize,
}
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontURLAttribute: Ref;
    static kCTFontNameAttribute: Ref;
    fn CTFontCreateWithName(name: Ref, size: f64, matrix: Ref) -> Ref;
    fn CTFontCreateForString(font: Ref, text: Ref, range: Range) -> Ref;
    fn CTFontCopyAttribute(font: Ref, key: Ref) -> Ref;
    fn CTFontCopyPostScriptName(font: Ref) -> Ref;
    fn CTFontManagerCreateFontDescriptorsFromURL(url: Ref) -> Ref;
    fn CTFontDescriptorCopyAttribute(descriptor: Ref, key: Ref) -> Ref;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(obj: Ref);
    fn CFStringCreateWithCharacters(allocator: Ref, text: *const u16, len: isize) -> Ref;
    fn CFURLGetFileSystemRepresentation(url: Ref, resolve: u8, out: *mut u8, len: isize) -> u8;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, i: isize) -> Ref;
    fn CFEqual(a: Ref, b: Ref) -> u8;
}
// Only own Core Foundation objects returned by Create and Copy functions.
struct Owned(Ref);
impl Owned {
    fn take(p: Ref) -> Option<Self> {
        if p.is_null() { None } else { Some(Self(p)) }
    }
    fn string(text: &[u16]) -> Option<Self> {
        // SAFETY: CF copies the supplied UTF-16 buffer during the call.
        unsafe { Self::take(CFStringCreateWithCharacters(ptr::null(), text.as_ptr(), text.len() as isize)) }
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
pub(super) fn lookup(ch: char) -> Option<(PathBuf, u32)> {
    let family = Owned::string(&"Helvetica".encode_utf16().collect::<Vec<_>>())?;
    let text = Owned::string(ch.encode_utf16(&mut [0; 2]))?;
    // SAFETY: All input references stay alive for the duration of each call.
    // The range is in UTF-16 units, including both units of a surrogate pair.
    unsafe {
        let base = Owned::take(CTFontCreateWithName(family.0, 16., ptr::null()))?;
        let font =
            Owned::take(CTFontCreateForString(base.0, text.0, Range { location: 0, length: ch.len_utf16() as isize }))?;
        let url = Owned::take(CTFontCopyAttribute(font.0, kCTFontURLAttribute))?;
        let mut buf = [0u8; 4096];
        if CFURLGetFileSystemRepresentation(url.0, 1, buf.as_mut_ptr(), buf.len() as isize) == 0 {
            return None;
        }
        let path = PathBuf::from(OsStr::from_bytes(CStr::from_bytes_until_nul(&buf).ok()?.to_bytes()));
        let name = Owned::take(CTFontCopyPostScriptName(font.0))?;
        let faces = Owned::take(CTFontManagerCreateFontDescriptorsFromURL(url.0))?;
        for i in 0..CFArrayGetCount(faces.0) {
            let face = CFArrayGetValueAtIndex(faces.0, i);
            if let Some(candidate) = Owned::take(CTFontDescriptorCopyAttribute(face, kCTFontNameAttribute))
                && CFEqual(candidate.0, name.0) != 0
            {
                return Some((path, i as u32));
            }
        }
        Some((path, 0))
    }
}
