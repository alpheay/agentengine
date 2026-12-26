//! The program as an agent uses it: every test starts real processes, in a copy of the game in `tests/ball`.
mod builds;
mod helper;
mod kept;
mod kits;
mod mcp;
mod new;
mod play;
mod processes;
#[cfg(unix)]
mod turns;
#[cfg(target_os = "macos")]
mod worktree;
