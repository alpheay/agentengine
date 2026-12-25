//! A small robot puts a house in order. Begin with `AGENTS.md`, then `src/state.rs` and `assets/levels/`.
mod house;
mod kit;
mod level;
mod pages;
mod proof;
mod rules;
mod show;
mod solve;
mod state;

fn main() {
    agentengine_game::run::<state::State>();
}
