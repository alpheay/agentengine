//! What the board shows. The rules are always ahead: they compute an act at once, and this plays its events one
//! after the other. Nothing here changes a battle.
use crate::data::Ground;
use crate::rules::{Battle, Cell, Event, Side};
use agentengine_game::prelude::*;

/// A piece as it is seen now.
#[derive(Clone, Default, Reflect)]
pub struct Figure {
    pub at: Vec2,
    pub health: i32,
    pub shield: i32,
    /// From 0 to 1, when it falls.
    pub faint: f32,
    /// Somebody has just hit it: 1, and then less.
    pub flash: f32,
    /// To the right, or to the left.
    pub left: bool,
}

#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
pub enum Tone {
    Bad,
    Good,
    Shield,
    Plain,
}

/// A word that rises from the board.
#[derive(Clone, Reflect)]
pub struct Float {
    pub at: Vec2,
    pub text: String,
    pub tone: Tone,
    pub age: f32,
}

/// A card in the hand of the player, and since when.
#[derive(Clone, Reflect)]
pub struct Held {
    pub name: String,
    pub age: f32,
}

/// A card that is being played.
#[derive(Clone, Reflect)]
pub struct Flying {
    pub name: String,
    pub side: Side,
    /// Its place in the hand, of so many.
    pub from: usize,
    pub of: usize,
    pub to: Vec2,
    pub age: f32,
}

/// Something between two pieces.
#[derive(Clone, Reflect)]
pub struct Bolt {
    pub from: Vec2,
    pub to: Vec2,
    /// From 0 to 1.
    pub part: f32,
}

#[derive(Clone, Default, Reflect)]
pub struct Show {
    pub figures: Vec<Figure>,
    pub grounds: Vec<Ground>,
    pub hand: Vec<Held>,
    pub queue: Vec<Event>,
    /// Seconds in the first event of the queue.
    pub clock: f32,
    pub floats: Vec<Float>,
    pub flying: Option<Flying>,
    pub bolt: Option<Bolt>,
    /// Whose turn is announced, and since when.
    pub banner: Option<(Side, f32)>,
    pub turn: Side,
    pub round: u32,
}

/// For the ears and the particles. Not a part of the state.
pub enum Cue {
    Sound(&'static str, f32, f32),
    Effect(&'static str, Vec2),
    Shake(f32),
}

pub fn middle(cell: Cell) -> Vec2 {
    Vec2::new(cell.x as f32, cell.y as f32)
}

/// Slow, fast, slow.
fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

/// In seconds at the usual speed.
fn lasts(event: &Event) -> f32 {
    match event {
        Event::Turn { .. } => 0.7,
        Event::Drew { side: Side::You, .. } => 0.09,
        Event::Dropped { .. } => 0.12,
        Event::Played { side: Side::They, .. } => 0.95,
        Event::Played { .. } => 0.,
        Event::Walked { way, .. } => 0.14 * (way.len() as f32 - 1.),
        Event::Struck { far, .. } => {
            if *far {
                0.26
            } else {
                0.2
            }
        }
        Event::Hurt { .. } => 0.24,
        Event::Shielded { .. } | Event::Healed { .. } | Event::Changed { .. } => 0.26,
        Event::Pushed { .. } => 0.2,
        Event::Burned { .. } | Event::Froze { .. } => 0.12,
        Event::Fell { .. } => 0.4,
        Event::Won { .. } => 0.8,
        Event::Drew { .. } | Event::Bare { .. } => 0.,
    }
}

impl Show {
    /// As the battle is, without a way there. The figures glide to their places if there are some.
    pub fn reset(&mut self, battle: &Battle) {
        let old = std::mem::take(&mut self.figures);
        *self = Self {
            figures: battle
                .pieces
                .iter()
                .enumerate()
                .map(|(i, piece)| Figure {
                    at: old.get(i).map_or(middle(piece.at), |figure| figure.at),
                    health: piece.health.max(0),
                    shield: piece.shield,
                    faint: if piece.alive() { 0. } else { 1. },
                    flash: 0.,
                    left: piece.side == Side::They,
                })
                .collect(),
            grounds: battle.tiles.iter().map(|tile| tile.ground).collect(),
            hand: battle.you.hand.iter().map(|name| Held { name: name.clone(), age: 1. }).collect(),
            turn: battle.turn,
            round: battle.round,
            ..Self::default()
        };
    }

    pub fn idle(&self) -> bool {
        self.queue.is_empty()
    }

    /// Everything that is still to come has happened.
    pub fn finish(&mut self, battle: &Battle) {
        while !self.queue.is_empty() {
            let event = self.queue.remove(0);
            self.end(battle, &event);
        }
        (self.clock, self.bolt) = (0., None);
    }

    pub fn advance(&mut self, battle: &Battle, seconds: f32, cues: &mut Vec<Cue>) {
        for figure in &mut self.figures {
            figure.flash = (figure.flash - seconds * 4.).max(0.);
        }
        for float in &mut self.floats {
            float.age += seconds;
        }
        self.floats.retain(|float| float.age < 1.1);
        for held in &mut self.hand {
            held.age += seconds;
        }
        if let Some(flying) = &mut self.flying {
            flying.age += seconds;
            let long = if flying.side == Side::You { 0.35 } else { 1.5 };
            if flying.age > long {
                self.flying = None;
            }
        }
        if let Some((_, age)) = &mut self.banner {
            *age += seconds;
            if *age > 1.3 {
                self.banner = None;
            }
        }
        let mut left = seconds;
        while let Some(event) = self.queue.first().cloned() {
            if self.clock == 0. {
                self.begin(battle, &event, cues);
            }
            let long = lasts(&event);
            self.clock += left;
            if self.clock < long {
                self.during(battle, &event, self.clock / long);
                break;
            }
            left = self.clock - long;
            self.clock = 0.;
            self.queue.remove(0);
            self.end(battle, &event);
        }
        // After an undo, or a push that was cut short, everybody goes where they belong.
        if self.queue.is_empty() {
            for (figure, piece) in self.figures.iter_mut().zip(&battle.pieces) {
                let to = middle(piece.at);
                figure.at += (to - figure.at) * f64::from((seconds * 14.).min(1.));
            }
        }
    }

    fn say(&mut self, piece: usize, text: String, tone: Tone) {
        let at = self.figures[piece].at + Vec2::new(0., 0.35);
        // Two words at one place would cover each other.
        let near = self.floats.iter().filter(|float| float.age < 0.3 && (float.at.x - at.x).abs() < 0.5);
        let at = at + Vec2::new(0., 0.26) * near.count() as f64;
        self.floats.push(Float { at, text, tone, age: 0. });
    }

    fn begin(&mut self, battle: &Battle, event: &Event, cues: &mut Vec<Cue>) {
        match event {
            Event::Turn { side, round } => {
                self.banner = Some((*side, 0.));
                (self.turn, self.round) = (*side, *round);
                cues.push(Cue::Sound("whoosh", 0.35, if *side == Side::You { 1.2 } else { 0.8 }));
            }
            Event::Drew { side: Side::You, .. } => cues.push(Cue::Sound("step", 0.5, 1.6)),
            Event::Played { side, card, name, at, .. } => {
                self.flying = Some(Flying {
                    name: name.clone(),
                    side: *side,
                    from: *card,
                    of: self.hand.len(),
                    to: middle(*at),
                    age: 0.,
                });
                cues.push(Cue::Sound("whoosh", 0.4, 1.4));
            }
            Event::Walked { piece, way } => {
                let (from, to) = (way[0], way[way.len() - 1]);
                if from.x != to.x {
                    self.figures[*piece].left = to.x < from.x;
                }
                cues.push(Cue::Sound("step", 0.7, 1.));
            }
            Event::Struck { by, target, far } => {
                let (from, to) = (self.figures[*by].at, self.figures[*target].at);
                if from.x != to.x {
                    self.figures[*by].left = to.x < from.x;
                }
                cues.push(if *far { Cue::Sound("shoot", 0.5, 1.) } else { Cue::Sound("whoosh", 0.5, 1.) });
            }
            Event::Hurt { piece, health, shield } => {
                let figure = &mut self.figures[*piece];
                let (lost, held) = (figure.health - health, figure.shield - shield);
                let at = figure.at;
                figure.flash = if lost > 0 { 1. } else { 0.3 };
                if held > 0 {
                    self.say(*piece, format!("{held} held"), Tone::Shield);
                    cues.push(Cue::Sound("hit", 0.6, 1.5));
                }
                if lost > 0 {
                    self.say(*piece, format!("-{lost}"), Tone::Bad);
                    cues.push(Cue::Sound("hit", 0.8, 0.9));
                    cues.push(Cue::Effect("sparks", at));
                    cues.push(Cue::Shake(0.12 + 0.05 * lost as f32));
                }
                if lost <= 0 && held <= 0 {
                    self.say(*piece, "nothing".into(), Tone::Plain);
                }
            }
            Event::Shielded { piece, .. } => {
                self.say(*piece, "shield".into(), Tone::Shield);
                cues.push(Cue::Sound("power", 0.4, 1.2));
            }
            Event::Healed { piece, health } => {
                let more = health - self.figures[*piece].health;
                self.say(*piece, format!("+{more}"), Tone::Good);
                cues.push(Cue::Sound("power", 0.4, 1.5));
                cues.push(Cue::Effect("healing", self.figures[*piece].at));
            }
            Event::Pushed { crash, .. } => {
                cues.push(Cue::Sound(if *crash { "land" } else { "whoosh" }, 0.6, 1.));
            }
            Event::Changed { at, ground } => {
                let sound = match ground {
                    Ground::Fire => ("shoot", 0.4, 0.6),
                    Ground::Plain => ("step", 0.4, 0.8),
                    _ => ("land", 0.7, 0.8),
                };
                cues.push(Cue::Sound(sound.0, sound.1, sound.2));
                cues.push(Cue::Effect("dust", middle(*at)));
            }
            Event::Fell { piece } => {
                cues.push(Cue::Sound("hurt", 0.7, 0.8));
                cues.push(Cue::Effect("smoke", self.figures[*piece].at));
            }
            Event::Won { side } => {
                let sound = if *side == Side::You { "win" } else { "lose" };
                cues.push(Cue::Sound(sound, 0.8, 1.));
                if *side == Side::You {
                    let middle = Vec2::new(battle.width as f32 * 0.5, battle.height as f32 * 0.6);
                    cues.push(Cue::Effect("confetti", middle));
                }
            }
            Event::Froze { piece } => {
                self.say(*piece, "cold".into(), Tone::Shield);
            }
            _ => {}
        }
    }

    fn during(&mut self, battle: &Battle, event: &Event, part: f32) {
        match event {
            Event::Walked { piece, way } => {
                let along = part * (way.len() - 1) as f32;
                let (step, rest) = (along as usize, ease(along.fract()));
                let to = way[(step + 1).min(way.len() - 1)];
                self.figures[*piece].at = middle(way[step]).lerp(middle(to), f64::from(rest));
            }
            Event::Pushed { piece, to, .. } => {
                let figure = &mut self.figures[*piece];
                figure.at = figure.at.lerp(middle(*to), f64::from(ease(part)));
            }
            Event::Struck { by, target, far } => {
                let own = battle.pieces[*by].at;
                let to = self.figures[*target].at;
                if *far {
                    self.bolt = Some(Bolt { from: self.figures[*by].at, to, part });
                } else {
                    // There and back.
                    let out = 1. - (2. * part - 1.).abs();
                    let from = middle(own);
                    self.figures[*by].at = from + (to - from) * f64::from(0.42 * ease(out));
                }
            }
            Event::Fell { piece } => self.figures[*piece].faint = part,
            _ => {}
        }
    }

    /// What stays of an event.
    fn end(&mut self, battle: &Battle, event: &Event) {
        match event {
            Event::Turn { side, round } => (self.turn, self.round) = (*side, *round),
            Event::Drew { side: Side::You, card } => self.hand.push(Held { name: card.clone(), age: 0. }),
            Event::Dropped { side: Side::You } => self.hand.clear(),
            Event::Played { side: Side::You, card, .. } if *card < self.hand.len() => {
                self.hand.remove(*card);
            }
            Event::Walked { piece, way } => self.figures[*piece].at = middle(way[way.len() - 1]),
            Event::Pushed { piece, to, .. } => self.figures[*piece].at = middle(*to),
            Event::Struck { by, .. } => {
                self.bolt = None;
                let own = &mut self.figures[*by];
                own.at = Vec2::new(own.at.x.round(), own.at.y.round());
            }
            Event::Hurt { piece, health, shield } => {
                (self.figures[*piece].health, self.figures[*piece].shield) = (*health, *shield);
            }
            Event::Shielded { piece, shield } => self.figures[*piece].shield = *shield,
            Event::Bare { piece } => self.figures[*piece].shield = 0,
            Event::Healed { piece, health } => self.figures[*piece].health = *health,
            Event::Changed { at, ground } => {
                let index = battle.index(*at);
                self.grounds[index] = *ground;
            }
            Event::Fell { piece } => self.figures[*piece].faint = 1.,
            _ => {}
        }
    }
}
