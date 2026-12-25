//! With `ffmpeg`, where the system has nothing of its own.
use crate::{Failure, Result};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub struct Writer {
    child: Child,
}

impl Writer {
    pub fn new(program: &Path, file: &Path, size: [u32; 2], rate: u32) -> Result<Self> {
        let (size, rate) = (format!("{}x{}", size[0], size[1]), rate.to_string());
        let mut command = Command::new(program);
        command.args(["-hide_banner", "-loglevel", "error", "-y"]);
        command.args(["-f", "rawvideo", "-pixel_format", "rgba", "-video_size", &size, "-framerate", &rate, "-i", "-"]);
        command.args(["-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18"]);
        // Or the colors are those of old television.
        command.args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p"]);
        command.args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]);
        command.args(["-movflags", "+faststart", "-f", "mp4"]).arg(file);
        let child = command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn();
        child.map(|child| Self { child }).map_err(|e| Failure {
            cause: format!("`{}` does not start: {e}", program.display()),
            fix: "install ffmpeg so that `ffmpeg -version` answers".into(),
        })
    }

    pub fn push(&mut self, rgba: &[u8]) -> Result<()> {
        let written = self.child.stdin.as_mut().map_or(Ok(()), |to| to.write_all(rgba));
        // It has ended, and says why.
        written.map_err(|_| self.end().err().unwrap_or_default())
    }

    pub fn finish(mut self) -> Result<()> {
        self.end()
    }

    fn end(&mut self) -> Result<()> {
        drop(self.child.stdin.take());
        let mut told = String::new();
        if let Some(mut errors) = self.child.stderr.take() {
            let _ = errors.read_to_string(&mut told);
        }
        let ended = self.child.wait();
        if ended.is_ok_and(|status| status.success()) {
            return Ok(());
        }
        let told = told.trim().lines().next_back().unwrap_or("it has ended without a word").to_owned();
        Err(Failure {
            cause: format!("ffmpeg has failed: {told}"),
            fix: "it needs `libx264`, see `ffmpeg -encoders`".into(),
        })
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // One that has ended already stays as it is.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
