//! The jobs that cargo and rustc may run beside their first one, as tokens in a pipe with a name. That is the protocol
//! of `make`, which both know: whoever wants to begin another job reads a byte, and writes it back afterwards.
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Tokens {
    pipe: File,
    path: PathBuf,
}

impl Tokens {
    /// `None` where there are no such pipes, as on Windows, or where cargo could not read the path.
    pub fn new(path: PathBuf) -> Option<Self> {
        if path.to_str().is_none_or(|path| path.contains(char::is_whitespace)) {
            return None;
        }
        let made = Command::new("mkfifo").arg(&path).stdin(Stdio::null()).stderr(Stdio::null()).status();
        made.ok().filter(|status| status.success())?;
        // The tokens are gone when nobody has the pipe open, so it stays open here.
        match open(&path) {
            Some(pipe) => Some(Self { pipe, path }),
            None => {
                let _ = std::fs::remove_file(path);
                None
            }
        }
    }
    pub fn put(&self, count: usize) {
        let _ = (&self.pipe).write_all(&vec![b'+'; count]);
    }
    /// All that nobody uses now.
    pub fn take(&self) -> usize {
        // A computer with more processors gets the rest of them back the next time.
        (&self.pipe).read(&mut [0; 512]).unwrap_or(0)
    }
    /// What cargo has to find in `CARGO_MAKEFLAGS`.
    pub fn flags(&self) -> String {
        let path = self.path.display();
        format!("-j --jobserver-fds=fifo:{path} --jobserver-auth=fifo:{path}")
    }
}

impl Drop for Tokens {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn open(path: &Path) -> Option<File> {
    use std::os::unix::fs::OpenOptionsExt;
    // `O_NONBLOCK`, which the standard library does not name.
    let flag = if cfg!(any(target_os = "linux", target_os = "android")) { 0o4000 } else { 4 };
    File::options().read(true).write(true).custom_flags(flag).open(path).ok()
}
#[cfg(not(unix))]
fn open(_: &Path) -> Option<File> {
    None
}
