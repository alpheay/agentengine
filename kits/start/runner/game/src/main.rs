//! Chasing Morning. Begin with `src/state.rs` for the rules, `assets/pieces` for the way, and `AGENTS.md` for the rest.
mod kit;
mod pilot;
mod sky;
mod state;
#[cfg(test)]
mod tests;
mod things;
mod way;

fn main() {
    agentengine_game::run::<state::State>();
}
