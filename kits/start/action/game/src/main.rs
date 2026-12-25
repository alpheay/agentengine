//! {{title}}. Begin with `AGENTS.md`, then `src/state.rs`. Levels, foes, heroes, loot and numbers are files in `assets`.
mod bot;
mod hero;
mod kit;
mod pages;
mod state;
mod tests;
mod things;

fn main() {
    agentengine_game::run::<state::State>();
}
