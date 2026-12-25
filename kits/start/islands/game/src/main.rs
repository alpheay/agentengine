//! A robot jumps from island to island in the sky. Begin with `AGENTS.md`, then `src/state.rs` and `assets/scenes/`.
mod bots;
mod foes;
mod kit;
mod places;
mod show;
mod state;
mod tests;

fn main() {
    agentengine_game::run::<state::State>();
}
