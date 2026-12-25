//! A village to click through: the pointer is a sword over a monster, a bubble over somebody who speaks, and so on.
use agentengine_game::canvas::Image;
use agentengine_game::prelude::*;
use agentengine_game::ui::Align;
use agentengine_game::{CursorShape, Cursors};

static PIXELS: Tuning<Cursors> =
    Tuning::new("assets/ui/cursors-pixel.toml", include_str!("../assets/ui/cursors-pixel.toml"));
static SMOOTH: Tuning<Cursors> = Tuning::new("assets/ui/cursors.toml", include_str!("../assets/ui/cursors.toml"));
static WOOD: Tuning<Theme> = Tuning::new("assets/ui/wood.toml", include_str!("../../adventure/assets/ui/wood.toml"));
/// In units per second.
const SPEED: f64 = 4.;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics2,
    /// Where the hero goes, and to what.
    pub goal: Option<Vec2>,
    /// Ticks in which something was in the way.
    pub stuck: u32,
    pub wants: Option<Entity>,
    pub says: String,
    /// One that was chosen from the page, for the pointer over the ground.
    pub chosen: String,
    pub is_smooth: bool,
}

/// Something that can be clicked.
#[derive(Clone, Debug, Default, Reflect, Component)]
pub struct Thing {
    /// What the pointer is over it.
    pub cursor: String,
    /// What the hero finds there.
    pub says: String,
    pub wide: f32,
}

/// Those of the scene: the name, the pointer, how wide it is, and what the hero finds there.
const THINGS: [(&str, &str, f32, &str); 8] = [
    ("house-door", "enter", 0.75, "Nobody is in, but the soup is still warm."),
    ("cherry", "look", 1.2, "A cherry tree. It is older than the village."),
    ("tree", "axe", 1., "Chop, chop. The tree does not mind yet."),
    ("skull", "sword", 0.75, "One less."),
    ("farmer", "talk", 0.75, "\"Two skulls are on my field. Would you?\""),
    ("boy", "question", 0.75, "\"Have you seen my cat?\""),
    ("chest", "open", 0.75, "Three apples and a letter without a name."),
    ("cow", "hand", 0.75, "It is warm, and it chews."),
];

#[derive(Clone, Reflect)]
pub enum Command {
    Go(Vec2),
    Choose(String),
    Smooth(bool),
}

impl Demo {
    /// What a click there means.
    fn under(&self, at: Vec2) -> Option<(Entity, &Thing)> {
        let far = |one: Entity| {
            let place = self.world.get::<Transform2>(one).map_or(Vec2::ZERO, |place| place.position);
            (at - place - Vec2::new(0., 0.45)).length()
        };
        let all = self.world.all::<Thing>().filter(|(one, thing)| far(*one) < f64::from(thing.wide));
        all.min_by(|a, b| far(a.0).total_cmp(&far(b.0)))
    }
    fn is_water(&self, at: Vec2) -> bool {
        let map = self.world.find("land").and_then(|land| self.world.get::<Tilemap>(land));
        map.is_some_and(|map| map.get(0, map.cell_at(at)) == Some("water".into()))
    }

    fn walk(&mut self, step: &mut Step<Command>) {
        let Some(hero) = self.world.find("hero") else { return };
        let Some(at) = self.world.get::<Transform2>(hero).map(|place| place.position) else { return };
        let animation = self.world.get::<SpriteAnimation>(hero);
        let is_busy = animation.is_some_and(|one| one.clip.starts_with("strike") && !one.finished);
        let way = self.goal.filter(|_| !is_busy).map(|goal| goal - at);
        let is_there = way.is_none_or(|way| way.length() < SPEED * step.seconds * 1.5) || self.stuck > 12;
        let Some(character) = self.world.get_mut::<Character2>(hero) else { return };
        self.stuck = if character.velocity.length() < SPEED * 0.25 { self.stuck + 1 } else { 0 };
        character.walk = way.filter(|_| !is_there).map_or(Vec2::ZERO, |way| way.normalized() * SPEED);
        if let Some(way) = way.filter(|_| !is_there) {
            return self.play(hero, "walk", Some(way));
        }
        if is_busy {
            return;
        }
        self.goal = None;
        self.play(hero, "idle", None);
        let Some(one) = self.wants.take() else { return };
        // It turns to what it has come for.
        let to = self.world.get::<Transform2>(one).map(|place| Vec2::new(place.position.x - at.x, 0.));
        self.play(hero, "idle", to);
        let Some(thing) = self.world.get::<Thing>(one).cloned() else { return };
        self.says = thing.says;
        if thing.cursor == "sword" {
            self.world.remove::<Thing>(one);
            self.play(one, "die", None);
        }
        if thing.cursor == "sword" || thing.cursor == "axe" {
            self.play(hero, "strike", None);
        }
        if let Some(lid) = self.world.get_mut::<SpriteAnimation>(one).filter(|_| thing.cursor == "open") {
            lid.play("chest-opens");
        }
    }
    /// A clip for the side to which somebody goes, or on which they looked before.
    fn play(&mut self, who: Entity, clip: &str, way: Option<Vec2>) {
        let Some(animation) = self.world.get_mut::<SpriteAnimation>(who) else { return };
        let before = animation.clip.rsplit('-').next().unwrap_or_default().to_owned();
        let side = match way {
            Some(way) if way.x.abs() >= way.y.abs() => "side",
            Some(way) if way.y > 0. => "up",
            Some(_) => "down",
            None => &before,
        };
        animation.play(&format!("{clip}-{side}"));
        if let (Some(way), Some(sprite)) = (way, self.world.get_mut::<Sprite>(who)) {
            sprite.flip_x = side == "side" && way.x < 0.;
        }
    }
}

/// One of the pictures, in an interface.
fn show(ui: &mut Ui, cursors: &Cursors, shape: &CursorShape, size: f32) {
    let [x, y, width, height] = shape.at;
    let source = Rect2::new(Vec2::new(x, y), Vec2::new(width, height));
    ui.canvas(size, size, |canvas, size| {
        let image = Image::new(cursors.image.as_str(), 1, 1);
        canvas.draw_texture_rect_region(&image, Rect2::new(Vec2::ZERO, size), source, Color::WHITE, false, true);
    });
}

impl Game for Demo {
    const NAME: &str = "cursors";
    type Command = Command;

    fn settings(settings: &mut Settings) {
        settings.title = "Click through the village".into();
        settings.cursors = Some(&PIXELS);
        settings.theme = Some(&WOOD);
    }
    fn types(types: &mut Types) {
        types.add::<Thing>();
        crate::kit::types(types);
    }

    fn new(start: &mut Start) -> Result<Self> {
        let says = "Click on somebody or something.".into();
        let mut world = start.load("ui/cursors")?;
        let all: Vec<_> = world.all::<Transform2>().map(|(one, _)| one).collect();
        for one in all {
            // The second skull is `skull 2`.
            let name = world.name(one).unwrap_or_default().trim_end_matches(|c: char| !c.is_alphabetic());
            if let Some((_, cursor, wide, says)) = THINGS.iter().find(|thing| thing.0 == name) {
                world.insert(one, Thing { cursor: (*cursor).into(), says: (*says).into(), wide: *wide });
            }
        }
        let physics = Physics2::new();
        Ok(Self { world, physics, goal: None, stuck: 0, wants: None, says, chosen: String::new(), is_smooth: false })
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Go(at) => {
                    self.stuck = 0;
                    let thing = self.under(*at).map(|(one, _)| one);
                    self.wants = thing;
                    // In front of it, on the side from which the hero comes.
                    let of = |one: Entity| self.world.get::<Transform2>(one).map(|place| place.position);
                    let from = self.world.find("hero").and_then(of).unwrap_or(*at);
                    self.goal = Some(match thing.and_then(of) {
                        Some(place) => place + Vec2::new(if from.x < place.x { -0.9 } else { 0.9 }, -0.05),
                        None => *at,
                    });
                }
                Command::Choose(name) => self.chosen.clone_from(name),
                Command::Smooth(is_smooth) => self.is_smooth = *is_smooth,
            }
        }
        self.walk(step);
        let is_gone = |one: &SpriteAnimation| one.finished && one.clip.starts_with("die");
        let all = self.world.all::<SpriteAnimation>();
        for one in all.filter(|(_, one)| is_gone(one)).map(|(one, _)| one).collect::<Vec<_>>() {
            self.world.despawn(one);
        }
        step.physics2(&mut self.world, &mut self.physics);
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }

    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("mouse left") && !self.is_water(input.pointer2()) {
            send.push(Command::Go(input.pointer2()));
        }
    }

    fn draw(&self, frame: &mut Frame) {
        frame.cursors = Some(if self.is_smooth { &SMOOTH } else { &PIXELS });
        let Some(at) = frame.pointer2() else { return };
        match self.under(at) {
            Some((_, thing)) => frame.cursor(&thing.cursor),
            None if self.is_water(at) => frame.cursor("forbidden"),
            None if !self.chosen.is_empty() => frame.cursor(&self.chosen),
            None => {}
        }
    }

    fn ui(&self, ui: &mut Ui, send: &mut Vec<Command>) {
        ui.anchor(Anchor::Bottom).offset(-150., 16.).padding_xy(20, 12).id("says").panel(|ui| ui.label(&self.says));
        let cursors = if self.is_smooth { SMOOTH.get() } else { PIXELS.get() };
        ui.anchor(Anchor::Right).offset(16., 0.).padding(14).gap(10).id("all").panel(|ui| {
            ui.gap(8).row(|ui| {
                for (name, is_smooth) in [("Pixels", false), ("Smooth", true)] {
                    if ui.grow(1).selected(self.is_smooth == is_smooth).button(name).clicked() {
                        send.push(Command::Smooth(is_smooth));
                    }
                }
            });
            ui.gap(4).grid(6, |ui| {
                for (number, (name, shape)) in cursors.shapes.iter().enumerate() {
                    let one = ui.width(42).height(42).selected(self.chosen == *name).tip(name);
                    let slot = one.slot(number as u64, |ui| {
                        ui.anchor(Anchor::Center);
                        show(ui, cursors, shape, 34.);
                    });
                    if slot.clicked() {
                        send.push(Command::Choose(name.clone()));
                    }
                }
            });
            ui.width(270).text_align(Align::Center).caption("Click one to have it over the ground");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monster_falls_and_a_farmer_speaks() -> Result<()> {
        let mut play = Play::<Demo>::new(1)?;
        play.step(2);
        for (cursor, says) in [("sword", "One less."), ("talk", "Would you?")] {
            let (one, _) = play.game().world.all::<Thing>().find(|(_, thing)| thing.cursor == cursor).unwrap();
            let at = play.game().world.get::<Transform2>(one).unwrap().position;
            play.send(Command::Go(at + Vec2::new(0., 0.4))).step(240);
            assert!(play.game().says.contains(says), "{}", play.game().says);
        }
        assert_eq!(play.game().world.all::<Thing>().count(), 8, "one of the nine has fallen");
        play.check()
    }

    #[test]
    fn both_files_have_the_same_shapes_and_the_scene_only_uses_these() -> Result<()> {
        let names = |cursors: &Cursors| cursors.shapes.keys().cloned().collect::<Vec<_>>();
        assert_eq!(names(PIXELS.get()), names(SMOOTH.get()));
        assert_eq!(names(PIXELS.get()).len(), 57);
        let play = Play::<Demo>::new(1)?;
        for (_, thing) in play.game().world.all::<Thing>() {
            assert!(PIXELS.shapes.contains_key(&thing.cursor), "{}", thing.cursor);
        }
        Ok(())
    }
}
