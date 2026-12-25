//! A race through rings. Begin with `AGENTS.md`, then `src/state.rs` and `assets/scenes/valley.toml`.
mod course;
mod kit;
mod race;
mod state;
mod tests;
mod view;

fn main() {
    agentengine_game::run::<state::State>();
}
