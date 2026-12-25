//! Shooter. Begin with `AGENTS.md`, then `src/state.rs` and `assets/scenes/dock.toml`.
mod arms;
mod bot;
mod cues;
mod foes;
mod kit;
mod state;
mod tests;

fn main() {
    agentengine_game::run::<state::State>();
}
