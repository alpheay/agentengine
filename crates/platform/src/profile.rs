//! The folder in which a game keeps what belongs to its player.
//!
//! Only [`GameFolders::open_game`] opens the real one. Everything else gets a folder that disappears, or one
//! that was named and that is not the real one: tests and agents must never touch a player's saves.
use agentengine_core::{Fault, Result};
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
};

/// A game, and the folders of its players that nothing but the game itself may open.
#[derive(Clone, Copy, Debug)]
pub struct GameFolders {
    /// The name of its folder in the data folder of the account. In capitals it starts the variables
    /// `<NAME>_PROFILE`, a folder to use instead, and `<NAME>_TESTING`, which locks the real folder.
    pub name: &'static str,
    /// Where an older version of the game kept its files, relative to the data folder. Read only.
    pub old: Option<&'static str>,
}

fn protected_bases() -> Result<Vec<PathBuf>> {
    // A packaged --check has no environment. Always guard the login
    // account, plus the launcher's data directory when it provided one.
    let mut bases: Vec<_> = data_dir().into_iter().collect();
    #[cfg(unix)]
    {
        use nix::unistd::{Uid, User};
        // Oracle launchers replace HOME. Keep protecting the login account.
        let account = User::from_uid(Uid::current())
            .map_err(|e| Fault::new(e.to_string()))?
            .ok_or_else(|| Fault::new("Could not resolve login home"))?;
        let login =
            account.dir.join(if cfg!(target_os = "macos") { "Library/Application Support" } else { ".local/share" });
        if !bases.contains(&login) {
            bases.push(login);
        }
    }
    #[cfg(windows)]
    {
        // APPDATA can be overridden by a launcher. Also protect the account's
        // roaming folder, including redirects configured through Windows.
        let roaming = dirs_sys::known_folder_roaming_app_data()
            .ok_or_else(|| Fault::new("Could not resolve account roaming folder"))?;
        if !bases.contains(&roaming) {
            bases.push(roaming);
        }
    }
    Ok(bases)
}

fn data_dir() -> Result<PathBuf> {
    let var = |key| {
        env::var_os(key).filter(|s| !s.is_empty()).map(PathBuf::from).ok_or_else(|| {
            Fault::new(format!("Missing {key}")).fix("Restore the account data directory environment variable")
        })
    };
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        Ok(var("HOME")?.join("Library/Application Support"))
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map_or_else(|| Ok(var("HOME")?.join(".local/share")), Ok)
    }
}

/// Only exposes read operations. Never creates or migrates the original folder.
pub struct OldFolder(PathBuf);

impl OldFolder {
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn read(&self, name: impl AsRef<Path>) -> Result<Vec<u8>> {
        let path = self.0.join(name);
        let full = path.canonicalize()?;
        if !full.starts_with(self.0.canonicalize()?) {
            return Err(Fault::new("File outside the old folder"));
        }
        fs::read(full).map_err(|e| Fault::from(e).at(path.display().to_string(), 0))
    }
}

/// Whether the lock is there. Some network folders have none, and the game runs there as well.
fn claimed(name: &str, taken: Result<(), fs::TryLockError>) -> Result<bool> {
    // Windows says "incorrect function" or "not supported".
    #[cfg(windows)]
    let without = |code| [1, 50].contains(&code);
    #[cfg(unix)]
    let without = |code| {
        use nix::errno::Errno;
        [Errno::ENOTSUP, Errno::EOPNOTSUPP, Errno::ENOSYS, Errno::ENOLCK].contains(&Errno::from_raw(code))
    };
    match taken {
        Ok(()) => Ok(true),
        Err(fs::TryLockError::WouldBlock) => {
            Err(Fault::new(format!("{name} is already running")).fix("Go on in the open window, or close it first"))
        }
        Err(fs::TryLockError::Error(error)) if error.raw_os_error().is_some_and(without) => Ok(false),
        Err(fs::TryLockError::Error(error)) => Err(Fault::new(format!("The profile cannot be locked: {error}"))
            .fix(format!("Check the rights of the folder, then start {name} again"))),
    }
}

pub struct Profile {
    path: PathBuf,
    name: &'static str,
    /// Open for as long as the game runs. The system lifts the lock with the process.
    lock: Option<fs::File>,
    _temporary: Option<tempfile::TempDir>,
}

impl GameFolders {
    fn var(&self, end: &str) -> String {
        format!("{}_{end}", self.name.to_uppercase().replace([' ', '-'], "_"))
    }
    fn testing(&self) -> bool {
        cfg!(test) || env::var_os(self.var("TESTING")).is_some()
    }
    fn protected(&self, base: &Path) -> Vec<PathBuf> {
        [Some(self.name), self.old].into_iter().flatten().map(|folder| base.join(folder)).collect()
    }
    pub fn real_folder(&self) -> Result<PathBuf> {
        assert!(!self.testing(), "Real profiles are disabled in tests, captures and benchmarks");
        Ok(data_dir()?.join(self.name))
    }
    /// The folder of the older version, if there was one.
    pub fn old_folder(&self) -> Result<Option<OldFolder>> {
        assert!(!self.testing(), "Real profiles are disabled in tests, captures and benchmarks");
        let Some(old) = self.old else { return Ok(None) };
        Ok(Some(OldFolder(data_dir()?.join(old))))
    }
    /// The safe choice for headless runs: the folder in `<NAME>_PROFILE`, or one that disappears.
    pub fn open(&self) -> Result<Profile> {
        let name = self.var("PROFILE");
        match env::var_os(&name) {
            Some(p) if p.is_empty() => {
                Err(Fault::new(format!("Empty {name}"))
                    .fix(format!("Set an explicit scratch directory or unset {name}")))
            }
            Some(p) => self.at(Path::new(&p)),
            None => Ok(Profile { name: self.name, ..Profile::disposable()? }),
        }
    }
    /// An explicit command-line profile gets the same protection as the variable.
    pub fn at(&self, path: &Path) -> Result<Profile> {
        self.create(self.override_folder(path, &protected_bases()?)?)
    }
    /// Only the shipped game entry point opts into persistent storage.
    pub fn open_game(&self) -> Result<Profile> {
        if self.testing() || env::var_os(self.var("PROFILE")).is_some() {
            return self.open()?.hold();
        }
        self.create(self.real_folder()?)?.hold()
    }
    fn create(&self, path: PathBuf) -> Result<Profile> {
        fs::create_dir_all(&path).map_err(|e| Fault::from(e).at(path.display().to_string(), 0))?;
        Ok(Profile { path, name: self.name, lock: None, _temporary: None })
    }
    fn override_folder(&self, p: &Path, bases: &[PathBuf]) -> Result<PathBuf> {
        if p.as_os_str().is_empty() {
            return Err(Fault::new("Empty profile path"));
        }
        if p.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(Fault::new("Profile paths cannot contain '..'")
                .at(p.display().to_string(), 0)
                .fix("Use an absolute path without '..'"));
        }
        let path = std::path::absolute(p)?;
        for protected in bases.iter().flat_map(|base| self.protected(base)) {
            guard(&path, &protected)?;
        }
        Ok(path)
    }
}

impl Profile {
    /// A new empty folder that disappears with the value. For libraries, examples and tests.
    pub fn disposable() -> Result<Self> {
        let dir = tempfile::Builder::new().prefix("agentengine-").tempdir()?;
        Ok(Self { path: dir.path().to_owned(), name: "game", lock: None, _temporary: Some(dir) })
    }
    /// Take the profile for this process alone. Two games on one profile would replace the
    /// journeys of each other with older ones.
    pub fn hold(mut self) -> Result<Self> {
        let path = self.path.join(format!("{}.lock", self.name.to_lowercase()));
        let file = fs::File::options().write(true).create(true).truncate(false).open(&path);
        let file = file.map_err(|e| Fault::from(e).at(path.display().to_string(), 0))?;
        let mut taken = file.try_lock();
        // The last game may still be saving its journey.
        for _ in 0..30 {
            if !matches!(taken, Err(fs::TryLockError::WouldBlock)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            taken = file.try_lock();
        }
        if claimed(self.name, taken).map_err(|fault| fault.at(path.display().to_string(), 0))? {
            self.lock = Some(file);
        }
        Ok(self)
    }
    /// Whether no other game can open the profile. Without [`Profile::hold`], and on a disk
    /// that has no locks, it is false.
    pub fn held(&self) -> bool {
        self.lock.is_some()
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}

// Compare directory identities as well as case-folded relative suffixes.
// A firmlink and /.vol/<device>/<inode> can survive canonicalization. Even
// when a save directory does not exist yet, an alias of its parent can.
#[cfg(unix)]
fn identity(path: &Path) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).map(|m| (m.dev(), m.ino()))
}
#[cfg(windows)]
fn identity(path: &Path) -> std::io::Result<same_file::Handle> {
    same_file::Handle::from_path(path)
}

fn guard(target: &Path, protected: &Path) -> Result<()> {
    fn check(a: &Path, b: &Path) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        let (a, b) = (lower(a), lower(b));
        assert!(!a.starts_with(&b) && !b.starts_with(&a), "The profile overlaps a real one");
    }
    fn resolve(p: &Path) -> Result<PathBuf> {
        for parent in p.ancestors() {
            match parent.canonicalize() {
                Ok(root) => return Ok(root.join(p.strip_prefix(parent).expect("ancestor"))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Fault::new("No accessible profile parent"))
    }
    check(target, protected);
    let target = resolve(target)?;
    let protected = resolve(protected)?;
    check(&target, &protected);
    let ancestors = |p: &Path| -> Result<Vec<_>> {
        let mut existing = Vec::new();
        for parent in p.ancestors() {
            match identity(parent) {
                Ok(id) => existing.push((id, p.strip_prefix(parent).expect("ancestor").to_owned())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Ok(existing)
    };
    let candidates = ancestors(&target)?;
    for (id, relative) in ancestors(&protected)? {
        for (candidate, suffix) in &candidates {
            if *candidate == id {
                check(suffix, &relative);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const GAME: GameFolders = GameFolders { name: "Example", old: Some("Older/app_userdata/Example") };
    fn legacy(base: &Path) -> PathBuf {
        base.join(GAME.old.unwrap())
    }
    #[test]
    fn guards() {
        assert!(std::panic::catch_unwind(|| GAME.real_folder()).is_err());
        assert!(std::panic::catch_unwind(|| GAME.old_folder()).is_err());
        let base = Profile::disposable().unwrap();
        let scratch = base.path().join("child");
        assert_eq!(GAME.at(&scratch).unwrap().path(), scratch);
        assert!(GAME.at(Path::new("")).is_err());
        let login = Profile::disposable().unwrap();
        let bases = [base.path().to_owned(), login.path().to_owned()];
        for root in &bases {
            for path in [root.join("example/nested"), legacy(root)] {
                assert!(std::panic::catch_unwind(|| GAME.override_folder(&path, &bases)).is_err());
                assert!(!path.exists());
            }
        }
        assert!(GAME.override_folder(Path::new(""), &bases).is_err());
        assert!(GAME.override_folder(&base.path().join("scratch"), &bases).is_ok());
    }

    #[test]
    #[cfg(unix)]
    fn aliases_are_not_disposable() {
        let base = Profile::disposable().unwrap();
        let protected = legacy(base.path());
        fs::create_dir_all(&protected).unwrap();
        let alias = base.path().join("alias");
        std::os::unix::fs::symlink(&protected, &alias).unwrap();
        let reject = |path: PathBuf| {
            assert!(std::panic::catch_unwind(|| guard(&path, &protected)).is_err(), "{}", path.display());
        };
        reject(alias.join("child"));
        #[cfg(target_os = "macos")]
        {
            let (dev, ino) = identity(&protected).unwrap();
            let volume = PathBuf::from(format!("/.vol/{dev}/{ino}"));
            let data = PathBuf::from("/System/Volumes/Data")
                .join(protected.canonicalize().unwrap().strip_prefix("/").unwrap());
            for path in [volume, data] {
                assert_eq!(identity(&path).unwrap(), (dev, ino));
                reject(path.clone());
                reject(path.join("child"));
            }
        }
        assert!(!protected.join("child").exists());
    }
    #[test]
    fn variables_have_the_name_of_the_game() {
        assert_eq!(GAME.var("PROFILE"), "EXAMPLE_PROFILE");
        assert_eq!(GameFolders { name: "Two Words", old: None }.var("TESTING"), "TWO_WORDS_TESTING");
    }
    #[test]
    fn a_failed_lock_is_no_lock() {
        let error = |code| Err(fs::TryLockError::Error(std::io::Error::from_raw_os_error(code)));
        assert_eq!(claimed("Example", Ok(())), Ok(true));
        let without = if cfg!(windows) {
            50
        } else if cfg!(target_os = "macos") {
            45
        } else {
            95
        };
        assert_eq!(claimed("Example", error(without)), Ok(false));
        // An input or output error.
        assert!(claimed("Example", error(if cfg!(windows) { 1117 } else { 5 })).is_err());
        assert!(claimed("Example", Err(fs::TryLockError::WouldBlock)).is_err());
    }
    #[test]
    fn temporary_profile_lifetime() {
        let p = Profile::disposable().unwrap();
        let dir = p.path().to_owned();
        assert!(dir.exists());
        drop(p);
        assert!(!dir.exists());
    }
}
