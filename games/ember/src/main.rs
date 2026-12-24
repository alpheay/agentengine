//! Ember. Begin with `src/state.rs` and `assets/scenes/main.toml`.
mod bot;
mod fight;
mod foes;
mod keeper;
mod show;
mod state;

fn main() {
    agentengine_game::run::<state::State>();
}
