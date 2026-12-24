//! Skirmish: turn-based tactics with cards on a small board. `src/rules.rs` has the rules, `cards.toml` the numbers.
mod board;
mod data;
mod mind;
mod pages;
mod rules;
mod show;
mod state;

fn main() {
    agentengine_game::run::<state::State>();
}
