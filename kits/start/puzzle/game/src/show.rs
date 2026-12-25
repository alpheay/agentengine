//! What one sees and hears of a turn, when the rules are done with it: hops, thuds, dust, doors, notes and a dance.
use super::house;
use super::rules::{At, Moved, Now, Way, Who};
use super::state::{Command, State, TUNE};
use crate::kit::grid::{self, OnGrid};
use crate::kit::prompts::Prompts;
use agentengine_game::fonts;
use agentengine_game::math::real;
use agentengine_game::{Hidden, canvas::Align, prelude::*};

/// What comes after the step itself, one after the other.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum Shown {
    /// A thing stands still again.
    Lands(usize),
    /// Doors and buttons do what the rules have decided.
    Doors,
    /// The battery is full again.
    Fills,
    /// The dog wakes up, or the battery is empty.
    Lost,
    Won,
    /// One thing after the other is glad to have its place.
    Cheers(usize),
    /// At the end of the last level the whole room is full of it.
    Confetti(Vec3),
    Page,
}

/// Goes down into the floor and comes up again: doors and buttons.
#[derive(Clone, Debug, Default, Reflect, Component)]
#[reflect(default)]
pub struct Sinks {
    /// In metres.
    pub deep: f32,
    pub down: bool,
}

/// Turns once in so many seconds, step by step: the hand of a clock.
#[derive(Clone, Debug, Default, Reflect, Component)]
#[reflect(default)]
pub struct Hand {
    pub seconds: u32,
}

/// The notes for the first, second, .. thing that gets to its place. Five tones of a scale, so that any two fit.
const NOTES: [f64; 9] = [1., 9. / 8., 5. / 4., 3. / 2., 5. / 3., 2., 9. / 4., 5. / 2., 3.];
pub const HINTS: Prompts = Prompts::new(30.);

pub fn types(types: &mut Types) {
    types.add::<Sinks>().add::<Hand>();
}

/// How the entity of somebody is called.
pub fn name(who: Who) -> String {
    match who {
        Who::Robot(one) => format!("robot-{one}"),
        Who::Thing(one) => format!("thing-{one}"),
        Who::Rug(one) => format!("rug-{one}"),
    }
}

/// A little less than so many ticks, so that somebody who goes on does not lose one at each cell.
fn seconds(ticks: u32) -> f32 {
    ticks as f32 / 60. - 0.001
}

impl State {
    fn everybody(&self) -> impl Iterator<Item = Who> + use<> {
        let robots = (0..self.now.robots.len()).map(Who::Robot);
        robots.chain((0..self.now.things.len()).map(Who::Thing)).chain((0..self.now.rugs.len()).map(Who::Rug))
    }
    fn entity(&self, who: Who) -> Option<Entity> {
        self.world.find(&name(who))
    }
    fn figure(&mut self, robot: usize) -> Option<&mut Animator> {
        let figure = self.world.find(&format!("robot-{robot}.body.figure"))?;
        self.world.get_mut::<Animator>(figure)
    }

    /// Behind the title the robot works without a sound.
    pub fn hear(
        &self,
        step: &mut Step<Command>,
        name: &str,
        at: impl Into<agentengine_game::Place>,
        volume: f32,
        pitch: f64,
    ) {
        if !self.menus.playing.is_empty() {
            let sound = step.sound(name, at);
            (sound.volume, sound.pitch) = (volume, pitch as f32);
        }
    }

    /// Send the pictures on their way, and put into the queue what they do when they arrive.
    pub fn turn(&mut self, step: &mut Step<Command>, old: &Now, seen: &[Moved]) {
        let mut ends: Vec<(f64, Shown)> = Vec::new();
        for who in self.everybody() {
            let path: Vec<At> = seen.iter().filter(|one| one.who == who).map(|one| one.to).collect();
            let Some(first) = seen.iter().find(|one| one.who == who) else { continue };
            let cells: Vec<_> = path.iter().map(|at| house::cell(&self.plan, *at)).collect();
            let slides = seen.iter().any(|one| one.beat > 0);
            let seconds = seconds(if slides { TUNE.slide } else { TUNE.step });
            let robot = matches!(who, Who::Robot(_));
            let Some(entity) = self.entity(who) else { continue };
            let at = self.world.global(entity).origin;
            if let Some(one) = self.world.get_mut::<OnGrid>(entity) {
                one.seconds = seconds;
                one.hop = if robot && path.len() == 1 { TUNE.hop } else { 0. };
            }
            grid::send(&mut self.world, entity, &cells, !robot);
            let arrives = f64::from(seconds) * (f64::from(first.beat) + path.len() as f64);
            match who {
                Who::Robot(_) => {
                    self.hear(step, "piece", at, 0.35, 1.1);
                    if path.len() > 1 {
                        self.hear(step, "whoosh", at, 0.3, 1.);
                    }
                }
                Who::Thing(thing) => {
                    self.hear(step, "wood-push", at, 0.45, 1.);
                    ends.push((arrives, Shown::Lands(thing)));
                }
                Who::Rug(_) => self.hear(step, "card", at, 0.6, 1.),
            }
        }
        let one = f64::from(seconds(TUNE.step));
        let arrives = ends.iter().map(|end| end.0).fold(one, f64::max);
        ends.push((one, Shown::Doors));
        if self.now.power > old.power {
            ends.push((one, Shown::Fills));
        }
        if self.now.is_lost(&self.plan) {
            ends.push((arrives, Shown::Lost));
        }
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut time = 0.;
        for (at, shown) in ends {
            self.queue.pause(at - time);
            self.queue.push(shown, 0.);
            time = at;
        }
    }

    /// After an undo everything is where it was, and the pictures go there.
    pub fn arrange(&mut self, step: &mut Step<Command>) {
        self.queue.clear();
        for who in self.everybody() {
            let cell = house::cell(&self.plan, self.now.place(who));
            if let Some(one) = self.entity(who).and_then(|entity| self.world.get_mut::<OnGrid>(entity)) {
                (one.cell, one.hop, one.seconds) = (Some(cell), 0., seconds(TUNE.back));
                (one.way.bump, one.way.next) = (None, None);
            }
        }
        self.doors(step, false);
        self.wake(step, false);
    }

    /// A robot that could not go bumps against what is there.
    pub fn bump(&mut self, way: Way, seen: &[Moved]) {
        for (robot, way) in [way, way.mirrored()].into_iter().enumerate().take(self.now.robots.len()) {
            if let Some(entity) = self.entity(Who::Robot(robot))
                && !seen.iter().any(|one| one.who == Who::Robot(robot))
            {
                grid::bump(&mut self.world, entity, way.cell());
            }
        }
    }

    /// Not all of the dance: the result at once.
    pub fn hurry(&mut self, step: &mut Step<Command>) {
        if self.now.is_won(&self.plan) && self.queue.is_busy() {
            self.queue.clear();
            self.win(step);
        }
    }
    /// All things hop, one after the other, then comes the page.
    pub fn cheer(&mut self, _step: &mut Step<Command>) {
        self.queue.pause(0.2);
        for thing in 0..self.now.things.len() {
            self.queue.push(Shown::Cheers(thing), 0.12);
        }
        if self.is_last() {
            for (x, z) in [(-0.6, 0.5), (0.6, -0.5), (0.6, 0.5), (-0.6, -0.5), (0., 0.)] {
                let (wide, high) = self.plan.size();
                let at = vec3(x * wide as f64 * 0.5, 0.2, z * high as f64 * 0.5) * house::CELL;
                self.queue.push(Shown::Confetti(at), 0.3);
            }
        }
        self.queue.pause(1.1);
        self.queue.push(Shown::Page, 0.);
    }

    /// Once in each tick: what is due from the queue, and what always moves.
    pub fn show(&mut self, step: &mut Step<Command>) {
        let mut seconds = step.seconds;
        while let Some(shown) = self.queue.step(std::mem::take(&mut seconds)) {
            self.begin(step, &shown);
        }
        self.world.each::<(&mut Transform, &Sinks)>(|_, (place, sinks)| {
            let to = if sinks.down { -sinks.deep } else { 0. };
            place.position.y += (to - place.position.y) * 0.25;
        });
        let awake = self.now.awake;
        for robot in 0..self.now.robots.len() {
            let Some(who) = self.entity(Who::Robot(robot)) else { continue };
            let moves = self.world.get::<OnGrid>(who).is_some_and(OnGrid::is_moving);
            let place = self.world.global(who);
            let eyes = place.origin + place.basis * Vec3::FORWARD * 1.6 + vec3(0., 3., 0.6);
            if let Some(figure) = self.figure(robot) {
                // It hops, so its legs never run.
                figure.set("grounded", !moves).set("rising", if moves { 1. } else { 0. }).set("speed", 0.);
                // Up to the viewer, or nobody would see its face from there.
                figure.look_at("head", eyes);
                // Not every hero has faces.
                if figure.layers.contains_key("face") {
                    figure.play_on("face", if awake { "surprised" } else { "happy" }, 0.1);
                }
            }
        }
        // The clock ticks, and the dog breathes.
        let ticks = step.tick.0;
        for hand in self.world.having::<&Hand>() {
            let turns = self.world.get::<Hand>(hand).map_or(60, |hand| hand.seconds.max(1));
            if ticks.is_multiple_of(60) {
                if let Some(place) = self.world.get_mut::<Transform>(hand) {
                    *place = place.turned(Vec3::FORWARD, 360. / turns as f32);
                }
                if turns == 60 && !self.menus.is_paused() {
                    let at = self.world.global(hand).origin;
                    self.hear(step, "clock", at, 0.08, 1.);
                }
            }
        }
        if let Some(dog) = self.world.find("dog.body")
            && !self.now.awake
        {
            let breath = 1. + 0.035 * real::sin(step.time * 2.1);
            if let Some(place) = self.world.get_mut::<Transform>(dog) {
                place.scale = vec3(1., breath, breath);
            }
        }
        let solved = self.now.at_home(&self.plan) as f32 / self.now.things.len().max(1) as f32;
        if !self.menus.playing.is_empty() {
            step.music("puzzle");
            step.heat(0.15 + 0.85 * solved);
        }
    }

    fn begin(&mut self, step: &mut Step<Command>, shown: &Shown) {
        match *shown {
            Shown::Lands(thing) => {
                let Some(entity) = self.entity(Who::Thing(thing)) else { return };
                let at = self.world.global(entity).origin;
                self.hear(step, "thud-wood", at, 0.5, 1.);
                step.effect(&mut self.world, "puff", at);
                if self.now.is_home(&self.plan, thing) {
                    let home = self.now.at_home(&self.plan).max(1);
                    self.hear(step, "star-1", at, 1., NOTES[(home - 1).min(NOTES.len() - 1)]);
                    step.effect(&mut self.world, "home", at);
                }
            }
            Shown::Doors => self.doors(step, true),
            Shown::Fills => {
                self.hear(step, "power", (), 0.7, 1.);
            }
            Shown::Lost => self.wake(step, true),
            Shown::Won => {
                if !self.menus.playing.is_empty() {
                    step.stinger("won");
                }
                for robot in 0..self.now.robots.len() {
                    if let Some(figure) = self.figure(robot) {
                        figure.play("dance", 0.2);
                    }
                    // It dances for the viewer, and not for the wall.
                    if let Some(entity) = self.entity(Who::Robot(robot))
                        && let Some(one) = self.world.get_mut::<OnGrid>(entity)
                    {
                        one.looks = [0, -1];
                    }
                    if let Some(at) = self.entity(Who::Robot(robot)).map(|robot| self.world.global(robot).origin) {
                        step.effect(&mut self.world, "confetti", at + Vec3::UP * 2.2);
                    }
                }
            }
            Shown::Cheers(thing) => {
                if let Some(entity) = self.entity(Who::Thing(thing)) {
                    let at = self.world.global(entity).origin;
                    if let Some(one) = self.world.get_mut::<OnGrid>(entity) {
                        (one.hop, one.seconds) = (0.5, 0.6);
                        one.way.cells.extend(one.cell);
                    }
                    self.hear(step, "star-1", at, 1., NOTES[thing.min(NOTES.len() - 1)]);
                    step.effect(&mut self.world, "home", at);
                }
            }
            Shown::Confetti(at) => {
                self.hear(step, "star-1", at, 1., 2.);
                step.effect(&mut self.world, "confetti", at);
            }
            Shown::Page if self.menus.playing.is_empty() => {}
            Shown::Page => self.win(step),
        }
    }

    /// Doors and buttons, and the pale pictures of what is not at its place yet.
    fn doors(&mut self, step: &mut Step<Command>, heard: bool) {
        for (at, ground) in self.plan.cells.clone().iter().enumerate() {
            let on = |who: &[At]| who.iter().any(|one| usize::from(*one) == at);
            let taken = on(&self.now.robots) || on(&self.now.things);
            for (name, down) in [
                ("button", ground.button.map(|_| taken)),
                ("door", ground.door.map(|colour| self.now.is_open(&self.plan, colour) || taken)),
            ] {
                let (Some(down), Some(entity)) = (down, self.world.find(&format!("{name}-{at}"))) else { continue };
                let place = self.world.global(entity).origin;
                if let Some(sinks) = self.world.get_mut::<Sinks>(entity)
                    && std::mem::replace(&mut sinks.down, down) != down
                    && heard
                {
                    let sound = match (name, down) {
                        ("button", _) => "button",
                        (_, true) => "slide-open",
                        _ => "slide-close",
                    };
                    self.hear(step, sound, place, 0.6, 1.);
                }
            }
            if ground.mark.is_some()
                && let Some(ghost) = self.world.find(&format!("ghost-{at}"))
            {
                if taken {
                    self.world.insert(ghost, Hidden {});
                } else {
                    self.world.remove::<Hidden>(ghost);
                }
            }
        }
    }

    /// The dog is awake, or the robot has no power left. Or not any more.
    fn wake(&mut self, step: &mut Step<Command>, lost: bool) {
        let awake = self.now.awake;
        if let Some(dog) = self.world.find("dog.body")
            && let Some(animator) = self.world.get_mut::<Animator>(dog)
        {
            if awake {
                animator.stand_up("call", 0.15);
                self.hear(step, "shock", (), 0.6, 1.);
            } else if animator.state != "die" {
                animator.play("die", 0.4);
            }
        }
        let empty = lost && !awake;
        for robot in 0..self.now.robots.len() {
            if let Some(figure) = self.figure(robot) {
                if empty {
                    figure.play("sleep", 0.2);
                } else if ["sleep", "sleeping", "dance"].contains(&figure.state.as_str()) {
                    figure.play("ground", 0.15);
                }
            }
        }
        if empty {
            self.hear(step, "lose", (), 0.5, 1.);
        }
    }

    /// A small window or one that is higher than wide sees all of the room too.
    pub fn fit(&self, frame: &mut Frame) {
        let shape = frame.size.x / frame.size.y;
        if let Some(eye) = &mut frame.eye
            && shape < 1.6
        {
            eye.lens.fov *= 1.6 / shape;
        }
    }

    /// The way of a hint, how deep the dog sleeps, and what is left in the battery.
    pub fn draw_signs(&self, frame: &mut Frame) {
        let time = frame.time;
        for (i, (at, way)) in self.hint.iter().enumerate() {
            let last = i + 1 == self.hint.len();
            let from = house::place(&self.plan, *at);
            let to = house::place(&self.plan, self.plan.next(*at, *way));
            let wave = 0.55 + 0.45 * real::sin(time * 6. - i as f64 * 0.8);
            let (ahead, side) = ((to - from) * 0.5, (to - from).cross(Vec3::UP) * 0.5);
            let middle = from.lerp(to, 0.5) + Vec3::UP * 0.5;
            let size = if last { 0.75 } else { 0.4 };
            let corners =
                [ahead * size, side * size * 0.8 - ahead * size * 0.6, side * -size * 0.8 - ahead * size * 0.6];
            let Some(points) = corners.map(|corner| frame.at(middle + corner)).into_iter().collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let color = Color::hex(if last { 0x17c9b2ff } else { 0xffffffff }).with_alpha(0.55 + 0.45 * wave);
            frame.canvas.draw_colored_polygon(&points, color, &[], None);
            frame.canvas.draw_polyline(
                &[points.clone(), points[..2].to_vec()].concat(),
                Color::hex(0x2a2430ff),
                4.,
                true,
            );
        }
        if let Some(dog) = self.world.find("dog.body").filter(|_| !self.now.awake) {
            let head = frame.place(dog).origin + vec3(0.3, 0.7, -0.2);
            for i in 0..3 {
                let part = (time * 0.35 + f64::from(i) / 3.) % 1.;
                let sway = 0.12 * real::sin(part * 9.);
                if let Some(at) = frame.at(head + vec3(0.5 * part + sway, 1.5 * part, 0.)) {
                    let (size, seen) = (18. + 26. * part as f32, real::sin(part * std::f64::consts::PI));
                    for (x, y) in [(-2., -2.), (2., -2.), (-2., 2.), (2., 2.)] {
                        let color = Color::hex(0x2a2430ff).with_alpha(seen);
                        frame.write(fonts::TITLE, "z", at + Vec2::new(x, y), size, color, Align::Center);
                    }
                    frame.write(fonts::TITLE, "z", at, size, Color::WHITE.with_alpha(seen), Align::Center);
                }
            }
        }
        if self.plan.full > 0
            && let Some(robot) = self.entity(Who::Robot(0))
            && let Some(at) = frame.at(frame.place(robot).origin + Vec3::UP * 1.75)
        {
            let share = f32::from(self.now.power) / f32::from(self.plan.full);
            let color = Color::hex(if share > 0.35 { 0x5fd17aff } else { 0xff6a4dff });
            let (wide, high) = (74., 30.);
            let corner = at - Vec2::new(wide / 2., high / 2.);
            frame.rounded(Rect2::new(corner, Vec2::new(wide, high)), 9., Color::hex(0x2a2430e0));
            frame.rounded(Rect2::new(corner + Vec2::new(4., 4.), Vec2::new((wide - 8.) * share, high - 8.)), 6., color);
            frame.write(
                fonts::TITLE,
                &self.now.power.to_string(),
                at - Vec2::new(0., 13.),
                22.,
                Color::WHITE,
                Align::Center,
            );
        }
    }
}
