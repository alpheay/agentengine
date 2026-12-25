//! Karts against seven others. Begin with `src/state.rs` and `assets/rules.toml`.
mod bots;
mod course;
mod items;
mod kit;
mod pages;
mod race;
mod rivals;
mod signs;
mod state;
mod tests;
mod view;

fn main() {
    agentengine_game::run::<state::State>();
}
