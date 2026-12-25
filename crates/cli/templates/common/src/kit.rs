//! Finished pieces of Agent Engine. `agentengine kits` lists them, and `agentengine add NAME` copies one into this game,
//! where it can be changed like all other code.
#![allow(dead_code)] // A game rarely calls all that a piece can do.

// <kits> `agentengine add` writes these lines.
/// The components of the pieces. `types` of the game calls it.
pub fn types(_types: &mut agentengine_game::prelude::Types) {}
// </kits>
