//! What has just happened in a game that runs: see it again as a film, or go back to it.
//!
//! The game keeps a copy of itself every few seconds, and what the hands did before each tick. That is enough to compute
//! the last ticks once more, aside and bit for bit, while the game itself stays where it is.
use crate::controls::Controls;
use crate::film::{Filming, Strip};
use crate::game::Game;
use crate::host::{Host, known, whole};
use crate::tape::{Hands, Tape};
use agentengine_core::{Fault, Result, Tick};
use agentengine_reflect::{Value, json, variant};
use std::collections::BTreeMap;

/// So many names, and so many times of each, are read at a glance.
const NAMES: usize = 8;
const TIMES: usize = 4;
/// Ticks between two times that are told as one.
const NEAR: usize = 6;

/// Such as `5 s` or `0.1 s`.
pub(crate) fn seconds(ticks: usize) -> String {
    format!("{} s", (ticks as f64 * Tick::DT * 10.).round() / 10.)
}

/// What to know if somebody has changed the game: the tick before each time, that after it and how many are lost there,
/// and how many are lost in the end.
pub(crate) fn changed(all: &[(u64, u64, usize)], end: usize) -> Option<String> {
    let outside = "changed from outside (`load`, `set`, `tune`, a file)";
    let mut told = match all {
        [] if end == 0 => return None,
        [] => format!("the game was {outside}"),
        [(before, after, _)] if before == after => format!("at tick {before} the game was {outside}"),
        [(before, after, _)] => format!("at tick {before} the game was {outside} and went on at tick {after}"),
        [(first, ..), .., (last, ..)] => {
            format!("the game was {outside} {} times, first at tick {first} and last at tick {last}", all.len())
        }
    };
    let lost = end + all.iter().map(|(.., lost)| lost).sum::<usize>();
    if lost > 0 {
        told = format!("{told}, too often to keep all of it: {} are missing", seconds(lost));
    }
    // Nobody can compare these with how they went.
    Some(format!("{told}; what was before that is played with the files and tables of now"))
}

/// What the hands did in some ticks, in one line, with the seconds since the first of them.
fn pressed<'a, G: Game>(hands: impl Iterator<Item = &'a Hands<G>>) -> String {
    // From and to of each time.
    let mut all: BTreeMap<String, Vec<[usize; 2]>> = BTreeMap::new();
    for (i, (controls, commands)) in hands.enumerate() {
        let sent = commands.iter().filter_map(|command| variant(command)).map(|name| format!("sent {name}"));
        for name in names(controls).into_iter().chain(sent) {
            let times = all.entry(name).or_default();
            match times.last_mut() {
                Some(last) if i <= last[1] + NEAR => last[1] = i,
                _ => times.push([i, i]),
            }
        }
    }
    if all.is_empty() {
        return "nothing was pressed".into();
    }
    let at = |tick: usize| format!("{:.1}", tick as f64 * Tick::DT);
    let one = |[from, to]: &[usize; 2]| if to - from < 12 { at(*from) } else { format!("{}-{}", at(*from), at(*to)) };
    // What came first is told first.
    let mut told: Vec<(&String, &Vec<[usize; 2]>)> = all.iter().collect();
    told.sort_by_key(|(_, times)| times[0]);
    let left = told.len().saturating_sub(NAMES);
    let mut parts: Vec<String> = told[..told.len() - left]
        .iter()
        .map(|(name, times)| {
            let more = times.len().saturating_sub(TIMES);
            let first: Vec<String> = times[..times.len() - more].iter().map(one).collect();
            let more = if more > 0 { format!(" and {more} times more") } else { String::new() };
            format!("{name} {}{more}", first.join(", "))
        })
        .collect();
    parts.extend((left > 0).then(|| format!("{left} others")));
    format!("pressed, at which second: {}", parts.join("; "))
}

fn names(controls: &Controls) -> Vec<String> {
    let mut all: Vec<String> = controls
        .fingers()
        .into_iter()
        .filter(|(_, value)| value.abs() > 0.05)
        .map(|(name, value)| {
            let name = controls.meaning(&name);
            if value < 0. { format!("{name} back") } else { name }
        })
        .collect();
    all.extend(controls.turning().then(|| "mouse".into()));
    all
}

impl<G: Game> Host<G> {
    /// From now on the last ticks can be seen again.
    pub fn remember(&mut self) {
        self.history = Some(Box::new(Tape::of_the_last()));
    }

    /// Do something with the history, and with no more ticks than it has.
    fn recall<T>(&mut self, ticks: u64, what: impl FnOnce(&mut Self, &mut Tape<G>, usize) -> Result<T>) -> Result<T> {
        let Some(mut tape) = self.history.take() else {
            return Err(Fault::new("this game does not remember its last ticks")
                .fix("a game that `agentengine run` or `play` has started does"));
        };
        let ticks = usize::try_from(ticks).unwrap_or(usize::MAX).min(tape.len());
        let done = if ticks == 0 {
            Err(Fault::new(format!("nothing has happened yet, the game is at tick {}", self.session.tick.0))
                .fix("`step 60` lets a second pass, and `resume` lets the game run"))
        } else {
            what(self, &mut tape, ticks)
        };
        self.history = Some(tape);
        done
    }

    /// A strip of the last ticks. `wish` is asked for in the game as it was before them. Returns also what the player
    /// did meanwhile.
    pub fn film_last(
        &mut self,
        ticks: u64,
        wish: &mut dyn FnMut(&mut Self) -> Result<Filming>,
    ) -> Result<(Strip, String)> {
        if self.film.is_some() {
            return Err(Fault::new("another film is being taken").fix("wait until it has ended"));
        }
        self.recall(ticks, |host, tape, there| {
            let played = host.replay_last(
                tape,
                there,
                &mut |host| {
                    let wish = Filming { ticks: there as u64, ..wish(host)? };
                    host.begin_film(wish)
                },
                &mut |host, moment| {
                    if moment.left < there
                        && let Some(mut film) = host.film.take()
                    {
                        film.after(host);
                        host.film = Some(film);
                    }
                    Ok(true)
                },
            );
            let astray = played.inspect_err(|_| host.film = None)?;
            if let Some(name) = host.film.as_ref().and_then(|film| film.lacks()) {
                host.film = None;
                // It says which names there are.
                host.entity(&name)?;
                return Err(Fault::new(format!("`{name}` was not there in the last {}", seconds(there))));
            }
            let mut strip = host.filmed()?;
            let mut notes = Vec::from([std::mem::take(&mut strip.note)]);
            if (there as u64) < ticks {
                notes.push(format!("only the last {} are remembered", seconds(there)));
            }
            notes.extend(changed(&tape.changes(there), tape.lost()));
            if let Some(tick) = astray {
                notes.push(format!(
                    "after tick {tick} it does not go exactly as it went: a table, a model or a sheet has changed since"
                ));
            }
            if let Some(fault) = &host.session.broken {
                notes.push(format!("then the game stopped: {}", fault.cause));
            }
            notes.retain(|note| !note.is_empty());
            strip.note = notes.join("; ");
            Ok((strip, pressed::<G>(tape.hands().skip(tape.len() - there))))
        })
    }

    /// Bring the game back to where it was so many ticks ago. Returns the new tick.
    pub fn back(&mut self, ticks: u64) -> Result<Tick> {
        self.recall(ticks, |host, tape, there| {
            if (there as u64) < ticks {
                return Err(Fault::new(format!("only the last {} are remembered", seconds(there)))
                    .fix("go back less far; `restart` begins anew"));
            }
            let mut found = None;
            let astray = host.replay_last(
                tape,
                there,
                &mut |host| {
                    found = Some(host.session.copy()?);
                    Ok(())
                },
                // Up to where the way can be compared with the one that it went.
                &mut |_, moment| Ok(!moment.ends || moment.left >= there),
            )?;
            if let Some(tick) = astray {
                return Err(Fault::new(format!(
                    "after tick {tick} the game does not go as it went, because a table, a model or a sheet has \
                     changed since"
                ))
                .fix("go back less far, or `load` a state"));
            }
            let found = found.ok_or_else(|| Fault::new("this moment is gone"))?;
            host.session.go_to(found)?;
            tape.cut(there, &host.session);
            Ok(host.session.tick)
        })
    }

    pub(crate) fn back_verb(&mut self, args: &Value) -> Result<Value> {
        known(args, "back", &["ticks"])?;
        let ticks = whole(args, "ticks", 0)?;
        if ticks == 0 {
            return Err(Fault::new("`back` needs to know how far").fix("such as `back 5s`"));
        }
        self.back(ticks).map(|tick| json!({"tick": tick.0}))
    }
}

#[cfg(test)]
mod tests;
