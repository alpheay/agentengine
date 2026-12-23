//! Errors as data: where, what went wrong and what to do about it.
use std::fmt;

pub type Result<T, E = Fault> = std::result::Result<T, E>;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fault {
    /// Path of the file at fault, or empty when no file is involved.
    pub file: String,
    /// One-based line, or 0 when unknown.
    pub line: u32,
    pub cause: String,
    /// A suggested fix, or empty.
    pub fix: String,
}

impl Fault {
    pub fn new(cause: impl Into<String>) -> Self {
        Self { cause: cause.into(), ..Self::default() }
    }
    pub fn at(mut self, file: impl Into<String>, line: u32) -> Self {
        self.file = file.into();
        self.line = line;
        self
    }
    pub fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = fix.into();
        self
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.file.is_empty() {
            write!(f, "{}", self.file)?;
            if self.line > 0 {
                write!(f, ":{}", self.line)?;
            }
            write!(f, ": ")?;
        }
        write!(f, "{}", self.cause)?;
        if !self.fix.is_empty() {
            write!(f, " (fix: {})", self.fix)?;
        }
        Ok(())
    }
}

impl std::error::Error for Fault {}

impl From<std::io::Error> for Fault {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string())
    }
}

/// Retry a short sharing violation (e.g. a sync client on Windows). The
/// operation must be safe to repeat. Missing files are reported immediately.
pub fn retry_io<T>(mut op: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    retry_owned((), |()| op().map_err(|e| ((), e)))
}

/// Retain ownership between attempts when publication consumes a staged file.
pub fn retry_owned<T, U>(
    mut item: T,
    mut op: impl FnMut(T) -> std::result::Result<U, (T, std::io::Error)>,
) -> std::io::Result<U> {
    use std::io::ErrorKind;
    for _ in 0..5 {
        match op(item) {
            Err((returned, e))
                if matches!(
                    e.kind(),
                    ErrorKind::PermissionDenied | ErrorKind::WouldBlock | ErrorKind::ResourceBusy
                ) || cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) =>
            {
                item = returned;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result.map_err(|(_, e)| e),
        }
    }
    op(item).map_err(|(_, e)| e)
}
