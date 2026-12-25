//! Each island can be finished with all of its stars. The rules are in `tests/*.play`.
#![cfg(test)]
use super::bots;
use super::state::{Command, State};
use agentengine_game::prelude::*;

/// Somebody follows the `guide` of each island, with the stick and the button alone. A new one belongs into the list.
#[test]
fn each_island_has_a_way_to_all_stars() -> Result<()> {
    for name in ["meadow", "dunes", "peak", "fair"] {
        let mut play = Play::<State>::scene(1, name)?;
        play.step(30);
        while !play.game().menus.is_over() && play.tick().0 < 9000 {
            let hero = play.game().hero().expect("a hero");
            let wish = bots::wish(play.game(), hero);
            play.send(Command::Move(wish)).step(1);
        }
        let game = play.game();
        let next = game.world.first::<bots::Guide>().and_then(|(_, guide)| bots::LETTERS.chars().nth(guide.next));
        let stars = game.has("star");
        println!("{name}: {:.0} s, {} coins, {} wounds", game.menus.played, game.has("coin"), game.wounds);
        assert!(game.has_won() && stars == 3, "{name}: {stars} stars, and nobody has come to {next:?}");
    }
    Ok(())
}
