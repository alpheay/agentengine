use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr};
use windows::{
    Win32::Graphics::DirectWrite::*,
    core::{Interface, OutRef, Result, implement, w},
};

// DirectWrite borrows the returned strings while MapCharacters holds Source.
#[implement(IDWriteTextAnalysisSource)]
struct Source(Vec<u16>);
impl IDWriteTextAnalysisSource_Impl for Source_Impl {
    fn GetTextAtPosition(&self, pos: u32, text: *mut *mut u16, len: *mut u32) -> Result<()> {
        let tail = self.0.get(pos as usize..).unwrap_or_default();
        // SAFETY: these are DirectWrite's out pointers. It does not modify the text.
        unsafe {
            *len = tail.len() as u32;
            *text = if tail.is_empty() { ptr::null_mut() } else { tail.as_ptr().cast_mut() }
        }
        Ok(())
    }
    fn GetTextBeforePosition(&self, pos: u32, text: *mut *mut u16, len: *mut u32) -> Result<()> {
        let prefix = self.0.get(..pos as usize).unwrap_or_default();
        unsafe {
            *len = prefix.len() as u32;
            *text = if prefix.is_empty() { ptr::null_mut() } else { prefix.as_ptr().cast_mut() }
        }
        Ok(())
    }
    fn GetParagraphReadingDirection(&self) -> DWRITE_READING_DIRECTION {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    }
    fn GetLocaleName(&self, pos: u32, len: *mut u32, locale: *mut *mut u16) -> Result<()> {
        unsafe {
            *len = (self.0.len() as u32).saturating_sub(pos);
            *locale = w!("en-US").as_ptr().cast_mut()
        }
        Ok(())
    }
    fn GetNumberSubstitution(&self, pos: u32, len: *mut u32, sub: OutRef<IDWriteNumberSubstitution>) -> Result<()> {
        unsafe { *len = (self.0.len() as u32).saturating_sub(pos) }
        sub.write(None)
    }
}
pub(super) fn lookup(ch: char) -> Option<(PathBuf, u32)> {
    let text: IDWriteTextAnalysisSource = Source(ch.encode_utf16(&mut [0; 2]).to_vec()).into();
    // SAFETY: All output variables are live and owned by this call. The file
    // reference key remains valid while the font file COM reference is held.
    unsafe {
        let factory: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        let fallback = factory.GetSystemFontFallback().ok()?;
        let (mut length, mut mapped, mut scale) = (0, None, 0.);
        fallback
            .MapCharacters(
                &text,
                0,
                ch.len_utf16() as u32,
                None,
                w!("Segoe UI"),
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                &mut length,
                &mut mapped,
                &mut scale,
            )
            .ok()?;
        let face = mapped?.CreateFontFace().ok()?;
        let mut count = 1;
        let mut file = None;
        face.GetFiles(&mut count, Some(&mut file)).ok()?;
        let file = file?;
        let loader: IDWriteLocalFontFileLoader = file.GetLoader().ok()?.cast().ok()?;
        let (mut key, mut size) = (ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size).ok()?;
        let n = loader.GetFilePathLengthFromKey(key, size).ok()? as usize;
        let mut path = vec![0u16; n + 1];
        loader.GetFilePathFromKey(key, size, &mut path).ok()?;
        Some((OsString::from_wide(&path[..n]).into(), face.GetIndex()))
    }
}
