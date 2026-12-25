#![doc = include_str!("../README.md")]
#[cfg(target_os = "macos")]
mod mac;
mod program;

use std::path::{Path, PathBuf};

/// Why there is no video, and what to do about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failure {
    pub cause: String,
    pub fix: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.cause)
    }
}
impl std::error::Error for Failure {}

pub type Result<T> = std::result::Result<T, Failure>;

/// For the encoder of the system. The part of a second that a picture is shown costs so many bits for each of its
/// pixels. Sharp edges and text need more than a film of people does.
#[cfg(target_os = "macos")]
const BITS: f64 = 0.16;

enum Maker {
    #[cfg(target_os = "macos")]
    System(mac::Writer),
    Program(program::Writer),
}

/// Takes one picture after the other and writes them as H.264 into an mp4 file, which everything can play.
pub struct Writer {
    maker: Option<Maker>,
    size: [u32; 2],
    file: PathBuf,
    /// Written in this folder first, so that nobody finds half a video, or what an encoder leaves behind.
    beside: PathBuf,
}

impl Writer {
    /// `size` is in pixels and even, and `rate` the pictures in a second. A file that is there already is replaced in the
    /// end.
    pub fn new(file: &Path, size: [u32; 2], rate: u32) -> Result<Self> {
        if size.iter().any(|side| *side < 16 || side % 2 == 1) || rate == 0 {
            let cause = format!("a video cannot have {}x{} pixels and {rate} pictures in a second", size[0], size[1]);
            return Err(Failure { cause, fix: "both sides are even and at least 16".into() });
        }
        #[cfg(target_os = "macos")]
        let own = {
            let (beside, pixels) = (beside(file)?, f64::from(size[0]) * f64::from(size[1]));
            match mac::Writer::new(&beside.join(NAME), size, rate, (pixels * f64::from(rate) * BITS) as u32) {
                Ok(maker) => {
                    return Ok(Self { maker: Some(Maker::System(maker)), size, file: file.to_owned(), beside });
                }
                Err(cause) => {
                    clear(&beside);
                    cause
                }
            }
        };
        #[cfg(not(target_os = "macos"))]
        let own = "this system has no encoder that can be used without a library";
        Self::with_program(file, size, rate, Path::new("ffmpeg")).map_err(|_| Failure {
            cause: format!("nothing here can make a video: {own}, and there is no `ffmpeg`"),
            fix: "install ffmpeg so that `ffmpeg -version` answers, or be content with the strip".into(),
        })
    }

    /// The same with `ffmpeg`, or with another program that takes its arguments.
    pub fn with_program(file: &Path, size: [u32; 2], rate: u32, program: &Path) -> Result<Self> {
        let beside = beside(file)?;
        let maker = program::Writer::new(program, &beside.join(NAME), size, rate).inspect_err(|_| clear(&beside))?;
        Ok(Self { maker: Some(Maker::Program(maker)), size, file: file.to_owned(), beside })
    }

    /// The next picture, four bytes for each pixel: red, green, blue and one that does not count.
    pub fn push(&mut self, rgba: &[u8]) -> Result<()> {
        if rgba.len() != self.size[0] as usize * self.size[1] as usize * 4 {
            return Err(Failure { cause: "a picture has another size than the video".into(), fix: String::new() });
        }
        match &mut self.maker {
            #[cfg(target_os = "macos")]
            Some(Maker::System(maker)) => maker.push(rgba).map_err(|cause| Failure { cause, fix: String::new() }),
            Some(Maker::Program(maker)) => maker.push(rgba),
            None => Ok(()),
        }
    }

    /// After this the file is there.
    pub fn finish(mut self) -> Result<()> {
        match self.maker.take() {
            #[cfg(target_os = "macos")]
            Some(Maker::System(maker)) => maker.finish().map_err(|cause| Failure { cause, fix: String::new() })?,
            Some(Maker::Program(maker)) => maker.finish()?,
            None => {}
        }
        std::fs::rename(self.beside.join(NAME), &self.file).map_err(|e| unwritten(&self.file, &e))
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // One that was not finished is worth nothing.
        drop(self.maker.take());
        clear(&self.beside);
    }
}

/// Of the video while it is made.
const NAME: &str = "video.mp4";

fn unwritten(file: &Path, error: &std::io::Error) -> Failure {
    Failure { cause: format!("{} cannot be written: {error}", file.display()), fix: String::new() }
}

/// An empty folder next to the file.
fn beside(file: &Path) -> Result<PathBuf> {
    let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let beside = file.with_file_name(format!(".{}-{name}", std::process::id()));
    clear(&beside);
    std::fs::create_dir(&beside).map_err(|e| unwritten(file, &e))?;
    Ok(beside)
}
fn clear(beside: &Path) {
    let _ = std::fs::remove_dir_all(beside);
}
