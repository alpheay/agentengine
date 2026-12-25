//! The Late Letter. Begin with `AGENTS.md`, `src/state.rs` and `assets/scenes/village.toml`.
mod bot;
mod fight;
mod folk;
mod guardian;
mod kit;
mod look;
mod maps;
mod state;
#[cfg(test)]
mod tests;
mod works;

fn main() {
    agentengine_game::run::<state::State>();
}
