//! Exercise production profile selection in a child with stand-in home folders.
//! The library dependency of this integration test is compiled without cfg(test).
use agentengine_platform::{GameFolders, Profile};
use std::{env, fs, path::PathBuf, process::Command};

const GAME: GameFolders = GameFolders { name: "Example", old: None };

#[test]
fn profile_selection() {
    if let Some(mode) = env::var_os("AGENTENGINE_PROFILE_PROBE") {
        let root = env::current_dir().unwrap();
        // Only a child inside our isolated test directory may exercise opt-in.
        assert!(root.join("profile-probe").is_file());
        assert_eq!(env::var_os("HOME").unwrap(), root);
        assert_eq!(env::var_os("APPDATA").unwrap(), root);
        assert_eq!(env::var_os("XDG_DATA_HOME").unwrap(), root);
        let real = if cfg!(target_os = "macos") {
            root.join("Library/Application Support/Example")
        } else {
            root.join("Example")
        };
        // The second start of the game, by a double click on its icon.
        let second = || {
            let mut command = Command::new(env::current_exe().unwrap());
            let result = command.env("AGENTENGINE_PROFILE_PROBE", "second").output().unwrap();
            (result.status.success(), String::from_utf8_lossy(&result.stdout).into_owned())
        };
        let alone = |game: Profile| {
            assert!(game.held());
            let (opened, said) = second();
            assert!(!opened && said.contains("Example is already running"), "{said}");
            drop(game);
            let (opened, said) = second();
            assert!(opened, "{said}");
        };
        let chosen = env::var_os("EXAMPLE_PROFILE").map(PathBuf::from);
        if mode == "second" {
            assert_eq!(GAME.open_game().unwrap().path(), chosen.unwrap_or(real));
            return;
        }
        if mode == "chosen" {
            let game = GAME.open_game().unwrap();
            assert_eq!(game.path(), chosen.unwrap());
            alone(game);
            assert!(!real.exists());
            return;
        }
        if mode == "empty" {
            assert!(GAME.open_game().is_err());
            assert!(GAME.open().is_err());
        } else {
            let scratch = GAME.open().unwrap();
            assert_ne!(scratch.path(), real);
            let temp = scratch.path().to_owned();
            drop(scratch);
            assert!(!temp.exists());
            let game = GAME.open_game().unwrap();
            if mode == "game" {
                assert_eq!(game.path(), real);
                alone(game);
                assert!(real.exists());
                return;
            }
            assert_ne!(game.path(), real);
            assert!(std::panic::catch_unwind(|| GAME.real_folder()).is_err());
        }
        assert!(!real.exists());
        return;
    }
    for (folder, mode) in [("out", "game"), ("deps", "game"), ("out", "empty"), ("out", "chosen"), ("game", "test")] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        // Windows writes a complete path as \\?\C:\..., which no launcher puts into APPDATA.
        let root = root.to_str().and_then(|r| r.strip_prefix(r"\\?\")).map(PathBuf::from).unwrap_or(root);
        fs::write(root.join("profile-probe"), []).unwrap();
        fs::create_dir(root.join(folder)).unwrap();
        let exe: PathBuf = root.join(folder).join(format!("probe{}", env::consts::EXE_SUFFIX));
        fs::copy(env::current_exe().unwrap(), &exe).unwrap();
        let mut command = Command::new(exe);
        command
            .current_dir(&root)
            .env("AGENTENGINE_PROFILE_PROBE", mode)
            .env("HOME", &root)
            .env("APPDATA", &root)
            .env("XDG_DATA_HOME", &root)
            .env_remove("EXAMPLE_PROFILE")
            .env_remove("EXAMPLE_TESTING");
        if mode == "empty" {
            command.env("EXAMPLE_PROFILE", "");
        }
        if mode == "chosen" {
            command.env("EXAMPLE_PROFILE", root.join("scratch"));
        }
        if mode == "test" {
            command.env("EXAMPLE_TESTING", "1");
        }
        let result = command.output().unwrap();
        assert!(result.status.success(), "{mode}: {}", String::from_utf8_lossy(&result.stdout));
    }
}
