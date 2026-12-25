//! A game of turns on a board. Begin with `AGENTS.md`, which has the map.
mod dice; // ROAD
mod files;
mod kit;
mod mind;
mod pages;
mod road; // ROAD
mod rules;
mod show;
mod state;
mod tests;
mod why;

fn main() {
    agentengine_game::run::<state::State>();
}
