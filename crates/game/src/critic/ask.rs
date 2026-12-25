//! What no program can answer, asked about this very game.
use super::events::says;
use super::words::names;
use super::{Critique, Topic};

/// Good to have, and better avoided. Players have to tell them apart in a moment.
const GOOD: [&str; 16] = [
    "coin", "heart", "gem", "star", "potion", "key", "chest", "apple", "ammo", "crystal", "ember", "orb", "berry",
    "food", "pickup", "fuel",
];
const HARM: [&str; 16] = [
    "spike", "spikes", "lava", "fire", "trap", "mine", "saw", "acid", "enemy", "raider", "slime", "wolf", "bat",
    "skeleton", "zombie", "thorn",
];
const MOST: usize = 8;

/// Five to eight, the most telling first.
pub fn questions(critique: &Critique) -> Vec<String> {
    let facts = &critique.facts;
    let [first, last] = critique.ticks;
    let middle = first + (last - first) / 2;
    let moment = |words: &[&str]| facts.moments.iter().find(|(_, what)| says(what, words));
    let mut all = Vec::new();
    let player = facts.player.as_str();
    if !facts.only.is_empty() {
        all.push(format!(
            "The run has only seen the page \"{}\": what does the critic say when its script opens the game and plays?",
            facts.only
        ));
    }
    if player.is_empty() {
        all.push(format!("Tick {middle}: what does the eye see first, and is it what matters now?"));
    } else {
        all.push(format!("Tick {middle}: is `{player}` found within a second, and is the next goal plain?"));
    }
    if let [figure, others @ ..] = &facts.figures[..] {
        let who = names(figure, others);
        all.push(if player.is_empty() {
            format!("Can {who} be told by the outline alone, also when they are small?")
        } else {
            format!("Can `{player}` and {who} be told apart by the outline alone, also when they are small?")
        });
    }
    if let Some((tick, what)) = moment(&["strikes", "hurt", "dies"]) {
        all.push(format!(
            "Ticks {} to {}: {what}. Can its weight be seen, before, in and after the blow?",
            tick.saturating_sub(12).max(first),
            (tick + 24).min(last)
        ));
    } else if let Some((tick, what)) = moment(&["jumps", "lands"]) {
        all.push(format!(
            "Ticks {tick} to {}: {what}. Does it have weight, with a crouch and a landing?",
            (tick + 40).min(last)
        ));
    }
    if let Some(who) = facts.alive.iter().find(|who| **who != player).or(facts.alive.first()) {
        all.push(format!(
            "Nobody saw `{who}` die in this run: let it happen, and look. Does it end with weight, or is it only gone?"
        ));
    }
    let things = |words: &[&str]| {
        let seen = facts.things.iter().chain(&facts.figures).filter(|name| says(name, words));
        seen.take(2).cloned().collect::<Vec<_>>()
    };
    let (good, harm) = (things(&GOOD), things(&HARM));
    if let ([a, others @ ..], [b, more @ ..]) = (&good[..], &harm[..]) {
        let (good, harm) = (names(a, others), names(b, more));
        all.push(format!("Is it plain by color and shape alone that {good} helps and {harm} hurts?"));
    }
    match &facts.things[..] {
        [a, b, c, ..] => all.push(format!(
            "Do `{a}`, `{b}` and `{c}` look as if one hand had made them: the same detail, colors and outlines?"
        )),
        _ => all.push("Does everything look as if one hand had made it: the same detail, colors and outlines?".into()),
    }
    if let Some(text) = facts.pages.first().filter(|_| !critique.flaws.iter().any(|one| one.fault == "no title")) {
        let text = text.chars().take(40).collect::<String>();
        all.push(format!("Do the letters, frames and colors around \"{text}\" belong to the world of the game?"));
    }
    if !facts.music.is_empty() {
        all.push(format!(
            "Does what is seen have the mood of the music {}?",
            names(&facts.music[0], &facts.music[1..])
        ));
    }
    let dim = critique.find(Topic::Picture).is_some();
    all.push(format!(
        "Tick {last}: is there light, a middle and a far end in the picture, {}?",
        if dim { "although it is dark, bright or still" } else { "or is everything equally strong" }
    ));
    let title = if facts.title.is_empty() { "this game" } else { &facts.title };
    all.push(format!("What in these pictures is only in \"{title}\", and in no other game?"));
    all.truncate(MOST);
    all
}
