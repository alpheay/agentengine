//! {{title}}. Begin with `src/state.rs` and `assets/scenes/main.toml`.
mod kit;
mod state;

fn main() {
    agentengine_game::run::<state::State>();
}
