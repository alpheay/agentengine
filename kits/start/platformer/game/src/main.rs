//! Far from Home. Begin with `src/state.rs` for the rules, `assets/scenes` for the levels, and `AGENTS.md` for the rest.
mod boss;
mod camp;
mod kit;
mod level;
mod pilot;
mod state;
#[cfg(test)]
mod tests;
mod things;

fn main() {
    agentengine_game::run::<state::State>();
}
