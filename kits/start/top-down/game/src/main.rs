//! The Seventh Night. Begin with `src/state.rs`, `assets/nights.toml` and `assets/scenes/valley.toml`.
mod bots;
mod camp;
mod kit;
mod nights;
mod pages;
mod ranger;
mod state;
mod wild;

fn main() {
    agentengine_game::run::<state::State>();
}
