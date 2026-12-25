//! A duel with cards over a small island. Begin with `AGENTS.md`, then `src/rules.rs`, `assets/cards.toml` and
//! `assets/duels/`.
mod duels;
mod kit;
mod proof;
mod rules;
mod show;
mod state;

fn main() {
    agentengine_game::run::<state::State>();
}
