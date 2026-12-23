//! Headless harness, image comparison and contact sheets.
/// WARP stores the whole scene in system memory. Keep one world alive at a time
/// there, without making simulations or tests on hardware wait for it.
/// Take this on the test thread before starting the loading jobs.
#[must_use]
pub fn software_world() -> Option<std::sync::MutexGuard<'static, ()>> {
    world_permit(std::env::var("AGENTENGINE_GPU").as_deref() == Ok("software"))
}

static WORLD: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn world_permit(software: bool) -> Option<std::sync::MutexGuard<'static, ()>> {
    software.then(|| WORLD.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// Say that the running test cannot do its work on this computer. Return from the test right after.
/// `cargo test -- --show-output` shows the reason. Otherwise the test counts as passed, so a program that
/// runs tests should look for this line.
///
/// Call it on the thread of the test, because only that output belongs to the test.
pub fn skipped(reason: impl std::fmt::Display) {
    let reason = reason.to_string();
    println!("skipped: {}", reason.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("; "));
}
/// Play the test that calls this alone, in a process of its own. True in that process.
///
/// `real::use_system_math` switches a whole test program to the maths library of the computer, at any
/// moment of another test. A test needs this when it compares two results that must both come from the
/// functions of the game:
///
/// `if !agentengine_testkit::own_process!() { return Ok(()) }`
#[macro_export]
macro_rules! own_process {
    () => {{
        fn here() {}
        $crate::play_alone(std::any::type_name_of_val(&here))
    }};
}

/// For [`own_process`], with the path of a function inside the test.
pub fn play_alone(here: &str) -> bool {
    const ALONE: &str = "AGENTENGINE_TEST_ALONE";
    let test = here.split_once("::").and_then(|(_, path)| path.strip_suffix("::here")).expect("the path of a test");
    if std::env::var_os(ALONE).is_some_and(|name| name == test) {
        return true;
    }
    let mut own = std::process::Command::new(std::env::current_exe().expect("the test program"));
    // With one thread the test would get the first one, whose stack is small on Windows.
    let out = own.args(["--exact", test, "--show-output", "--test-threads=2"]).env(ALONE, test).output();
    let out = out.expect("a second process");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{test} alone: {said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    said.lines().filter(|line| line.starts_with("skipped: ")).for_each(|line| println!("{line}"));
    false
}

use agentengine_core::{Fault, Result};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
fn size(w: u32, h: u32) -> Result<usize> {
    (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| n > 0 && n <= 512 * 1024 * 1024)
        .ok_or_else(|| Fault::new("Invalid image dimensions").fix("Use a nonempty image up to 512 MiB"))
}
fn png_error(path: &Path, e: impl std::fmt::Display) -> Fault {
    Fault::new(e.to_string()).at(path.display().to_string(), 0).fix("Check PNG data and file permissions")
}

impl Image {
    fn check(&self) -> Result<()> {
        if size(self.width, self.height)? != self.rgba.len() {
            return Err(Fault::new("Expected tightly packed RGBA8"));
        }
        Ok(())
    }
    pub fn write_png(&self, path: impl AsRef<Path>) -> Result<()> {
        self.check()?;
        let path = path.as_ref();
        let mut file = BufWriter::new(File::create(path).map_err(|e| png_error(path, e))?);
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        // Test artifacts are temporary. Compression changes the file size, never the pixels.
        encoder.set_compression(png::Compression::Fast);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header().map_err(|e| png_error(path, e))?;
        writer.write_image_data(&self.rgba).map_err(|e| png_error(path, e))?;
        writer.finish().map_err(|e| png_error(path, e))?;
        file.flush().map_err(|e| png_error(path, e))
    }
    pub fn read_png(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let mut decoder = png::Decoder::new(BufReader::new(File::open(path).map_err(|e| png_error(path, e))?));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| png_error(path, e))?;
        let mut bytes = vec![0; size(reader.info().width, reader.info().height)?];
        let frame = reader.next_frame(&mut bytes).map_err(|e| png_error(path, e))?;
        if frame.color_type == png::ColorType::Rgba {
            bytes.truncate(frame.buffer_size());
            return Ok(Self { width: frame.width, height: frame.height, rgba: bytes });
        }
        let mut rgba = Vec::with_capacity(bytes.len());
        for p in bytes[..frame.buffer_size()].chunks_exact(frame.color_type.samples()) {
            rgba.extend_from_slice(&match p {
                [g] => [*g, *g, *g, 255],
                [g, a] => [*g, *g, *g, *a],
                [r, g, b] => [*r, *g, *b, 255],
                [r, g, b, a] => [*r, *g, *b, *a],
                _ => return Err(png_error(path, "Unsupported channels")),
            });
        }
        Ok(Self { width: frame.width, height: frame.height, rgba })
    }

    pub fn contact_sheet(images: &[Self], columns: u32) -> Result<Self> {
        let Some(first) = images.first() else {
            return Err(Fault::new("Empty sheet"));
        };
        let count = u32::try_from(images.len()).map_err(|_| Fault::new("Too many images"))?;
        if columns == 0 {
            return Err(Fault::new("A sheet needs columns"));
        }
        let width = first.width.saturating_mul(columns);
        let height = first.height.saturating_mul(count.div_ceil(columns));
        let mut rgba = vec![0; size(width, height)?];
        for (i, image) in images.iter().enumerate() {
            first.compatible(image)?;
            let x = (i as u32 % columns) * image.width;
            let y = (i as u32 / columns) * image.height;
            for j in 0..image.height {
                let src = (j * image.width * 4) as usize;
                let dst = (((j + y) * width + x) * 4) as usize;
                let len = (4 * image.width) as usize;
                rgba[dst..dst + len].copy_from_slice(&image.rgba[src..src + len]);
            }
        }
        Ok(Self { width, height, rgba })
    }

    fn compatible(&self, other: &Self) -> Result<()> {
        self.check()?;
        other.check()?;
        if (self.width, self.height) != (other.width, other.height) {
            return Err(Fault::new("Image sizes differ"));
        }
        Ok(())
    }

    /// Symmetric 3x3 nearest-colour search. Count pixels with a perceptual
    /// distance over 6 in either direction. Zero mismatches is a pass.
    pub fn mismatches(&self, other: &Self) -> Result<usize> {
        self.compatible(other)?;
        let (w, h) = (self.width as usize, self.height as usize);
        let matches = |a: &Self, b: &Self, x: usize, y: usize| {
            let i = 4 * (y * w + x);
            let close = |j: usize| {
                let d = |k: usize| i32::from(a.rgba[i + k]) - i32::from(b.rgba[j + k]);
                2 * d(0).pow(2) + 4 * d(1).pow(2) + 3 * d(2).pow(2) + 9 * d(3).pow(2) <= 9 * 6 * 6
            };
            close(i)
                || (y.saturating_sub(1)..=(y + 1).min(h - 1))
                    .any(|v| (x.saturating_sub(1)..=(x + 1).min(w - 1)).any(|u| close(4 * (v * w + u))))
        };
        let mut bad = 0;
        for y in 0..h {
            for x in 0..w {
                if !matches(self, other, x, y) || !matches(other, self, x, y) {
                    bad += 1
                }
            }
        }
        Ok(bad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_process_is_another_one() {
        if own_process!() {
            return;
        }
        let failed = std::panic::catch_unwind(|| play_alone("agentengine_testkit::tests::no_such_test::here"));
        assert!(failed.is_err(), "a test that does not run is no success");
    }
    #[test]
    fn only_software_worlds_take_the_permit() {
        let first = world_permit(true).unwrap();
        assert!(world_permit(false).is_none());
        std::thread::spawn(|| assert!(matches!(WORLD.try_lock(), Err(std::sync::TryLockError::WouldBlock))))
            .join()
            .unwrap();
        drop(first);
        assert!(WORLD.try_lock().is_ok());
    }

    fn tile(left: usize, color: u8) -> Image {
        let mut rgba = vec![0; 16 * 16 * 4];
        for y in 0..16 {
            for x in 0..16 {
                let i = 4 * (16 * y + x);
                rgba[i..i + 4].copy_from_slice(&[
                    30,
                    if (left..left + 5).contains(&x) && (4..10).contains(&y) { color } else { 30 },
                    30,
                    255,
                ]);
            }
        }
        Image { width: 16, height: 16, rgba }
    }
    #[test]
    fn dither() {
        let a = tile(4, 170);
        let mut b = a.clone();
        for (i, c) in b.rgba.iter_mut().enumerate() {
            *c = c.saturating_add((i % 5) as u8)
        }
        assert_eq!(a.mismatches(&b), Ok(0))
    }
    #[test]
    fn one_pixel_edge() {
        assert_eq!(tile(4, 170).mismatches(&tile(5, 170)), Ok(0))
    }
    #[test]
    fn shifted() {
        assert!(tile(4, 170).mismatches(&tile(6, 170)).unwrap() > 0)
    }
    #[test]
    fn missing() {
        assert!(tile(4, 170).mismatches(&tile(4, 30)).unwrap() > 0)
    }
    #[test]
    fn wrong_color() {
        assert!(tile(4, 170).mismatches(&tile(4, 140)).unwrap() > 0)
    }
    #[test]
    fn round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("sheet.png");
        let sheet = Image::contact_sheet(&[tile(4, 170), tile(5, 170), tile(2, 50)], 2)?;
        assert_eq!((sheet.width, sheet.height), (32, 32));
        sheet.write_png(&path)?;
        assert_eq!(Image::read_png(path)?, sheet);
        Ok(())
    }
}
