//! How a level becomes a room in the world, with all that stands and grows there.
use super::level::{self, Level, Room};
use super::rules::{At, Now, Plan, Who};
use super::show;
use crate::kit::grid::{self, OnGrid};
use agentengine_game::math::real;
use agentengine_game::prelude::*;

/// How wide a cell is, in metres.
pub const CELL: f64 = 1.5;
const WALL: f64 = 0.3;
const HIGH: f64 = 2.5;
const LOW: f64 = 1.;

/// Where a cell is. The middle of the map is that of the world.
pub fn place(plan: &Plan, at: At) -> Vec3 {
    let (wide, high) = plan.size();
    let (x, y) = (usize::from(at) % wide, usize::from(at) / wide);
    vec3((x as f64 + 0.5 - wide as f64 / 2.) * CELL, 0., (y as f64 + 0.5 - high as f64 / 2.) * CELL)
}
/// The cell at a place on the floor.
pub fn at(plan: &Plan, at: Vec3) -> Option<At> {
    let (wide, high) = plan.size();
    let (x, y) = (at.x() / CELL + wide as f64 / 2., at.z() / CELL + high as f64 / 2.);
    let is_in = x >= 0. && y >= 0. && plan.is_inside(x as usize, y as usize);
    is_in.then(|| (y as usize * wide + x as usize) as At)
}
/// The same for the board of `move/grid`, which counts its rows from below.
pub fn cell(plan: &Plan, at: At) -> grid::Cell {
    let (wide, high) = (i32::from(plan.wide), plan.cells.len() as i32 / i32::from(plan.wide));
    [i32::from(at) % wide, high - 1 - i32::from(at) / wide]
}

/// The world of a level. `more` is how much more a battery holds, in percent.
pub fn build(start: &Start, name: &str, more: u32) -> Result<(World, Plan, Now)> {
    let mut world = start.load("room")?;
    let (level, room) = (level::level(&world, name)?, level::room(&world, name));
    let (plan, now) = level.plan(more)?;
    start.spawn(&mut world, &room.light, "light", ())?;
    let mut make = Make { start, world: &mut world, plan: &plan, room: &room, level: &level };
    make.board();
    make.floor()?;
    make.walls()?;
    make.garden()?;
    make.heavy()?;
    make.movable(&now)?;
    // Here the rules move things, and nothing falls.
    world.having::<&Body>().into_iter().for_each(|one| drop(world.remove::<Body>(one)));
    Ok((world, plan, now))
}

struct Make<'a> {
    start: &'a Start,
    world: &'a mut World,
    plan: &'a Plan,
    room: &'a Room,
    level: &'a Level,
}

impl Make<'_> {
    fn middle(&self, x: f64, y: f64) -> Vec3 {
        let (wide, high) = self.plan.size();
        vec3((x + 0.5 - wide as f64 / 2.) * CELL, 0., (y + 0.5 - high as f64 / 2.) * CELL)
    }
    /// From the middle to the walls, to the right and to the front.
    fn half(&self) -> (f64, f64) {
        let (wide, high) = self.plan.size();
        ((wide - 2) as f64 / 2. * CELL, (high - 2) as f64 / 2. * CELL)
    }
    /// One thing of the room.
    fn put(&mut self, name: &str, prefab: &str, at: Vec3, turn: f64, size: Vec3) -> Result<Entity> {
        let place = json!({"rotation": [0, turn, 0], "scale": [size.x(), size.y(), size.z()]});
        self.start.spawn(self.world, prefab, name, json!({"at": [at.x(), at.y(), at.z()], "transform": place}))
    }
    /// A block of this size with its upper side at `at`.
    fn block(&mut self, name: &str, at: Vec3, size: Vec3, material: Material) -> Result<()> {
        let mesh = json!({"mesh": {"box": {"size": [size.x(), size.y(), size.z()]}}});
        let block = self.start.spawn(self.world, "puzzle/part", name, mesh)?;
        self.world.insert(block, Transform::at(at - Vec3::UP * (size.y() / 2.)));
        self.world.insert(block, material);
        Ok(())
    }

    fn animator(&mut self, name: &str) -> Option<&mut Animator> {
        self.world.find(name).and_then(|who| self.world.get_mut::<Animator>(who))
    }

    /// The board of `move/grid`, for the pictures of all that moves, and the camera.
    fn board(&mut self) {
        let ((wide, high), half) = (self.plan.size(), self.half());
        let corner = vec3(-(wide as f64) / 2. * CELL, 0., high as f64 / 2. * CELL);
        let board = self.world.spawn("board");
        // Only its size counts, because the rules are in `rules.rs`.
        let rows = vec![".".repeat(wide); high].join("\n");
        self.world
            .with(board, Transform::at(corner))
            .with(board, grid::Grid { rows, cell: CELL as f32, ..Default::default() });
        // So near that the room fills the picture, and so far that all corners of it are seen.
        let Some(camera) = self.world.find("camera") else { return };
        let lens = f64::from(self.world.get::<Camera>(camera).map_or(24., |camera| camera.fov)).to_radians() / 2.;
        let Some(place) = self.world.get_mut::<Transform>(camera) else { return };
        let (right, up, ahead) = (place.right(), place.up(), place.forward());
        let tall = real::sin(lens) / real::cos(lens);
        let (x, z) = (half.0 + WALL, half.1 + WALL);
        let target = vec3(0., 0., 0.1);
        let mut far = 0f64;
        for corner in [
            vec3(-x, HIGH, -z),
            vec3(x, HIGH, -z),
            vec3(-x, HIGH, z - 1.),
            vec3(x, HIGH, z - 1.),
            vec3(-x, 0., z),
            vec3(x, 0., z),
        ] {
            let to = corner - target;
            let need = (to.dot(right).abs() / (tall * 1.6 * 0.96)).max(to.dot(up).abs() / (tall * 0.82));
            far = far.max(need - to.dot(ahead));
        }
        place.position = target - ahead * far;
        if let Some(eye) = self.level.eye {
            *place = Transform::at(eye).look_at(target);
        }
    }

    fn floor(&mut self) -> Result<()> {
        let (wide, high) = self.plan.size();
        self.block("ground", vec3(0., -0.4, 0.), vec3(160., 0.2, 160.), self.room.ground.clone())?;
        for (x, y) in (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))) {
            if !self.plan.is_inside(x, y) {
                continue;
            }
            let (at, cell) = (self.middle(x as f64, y as f64), y * wide + x);
            // Two tones, so that the eye counts the cells.
            let tone = if (x + y) % 2 == 1 { 0.9 } else { 1. };
            let mut material = self.room.floor.clone();
            (material.color, material.mapping) = (material.color * tone, agentengine_game::Mapping::World);
            self.block("floor", at, vec3(CELL, 0.5, CELL), material)?;
            let own = self.plan.cells[cell];
            if self.level.letter(x, y) == '#' {
                self.inner(x, y)?;
            }
            if own.ice {
                let color = Color::hex(0xbfe6fbff) * (0.5 + tone / 2.);
                let ice = Material { color, roughness: 0.08, ..Material::default() };
                self.block("ice", at + Vec3::UP * 0.01, vec3(CELL, 0.1, CELL), ice)?;
            }
            for (what, colour) in [("button", own.button), ("door", own.door)] {
                let Some(colour) = colour else { continue };
                let look = match colour {
                    '(' => "red",
                    '[' => "blue",
                    _ => "yellow",
                };
                let solid = |x: usize| self.plan.cells[y * wide + x].solid;
                let turn = if solid(x - 1) || solid(x + 1) { 0. } else { 90. };
                self.put(&format!("{what}-{cell}"), &format!("puzzle/{what}-{look}"), at, turn, Vec3::ONE)?;
            }
            if own.quiet {
                let rug = Material { color: self.room.rug.color * tone, ..self.room.rug.clone() };
                self.block("quiet", at + Vec3::UP * 0.01, vec3(CELL, 0.1, CELL), rug)?;
            }
            if own.socket {
                self.put("socket", "puzzle/socket", at, 0., Vec3::ONE)?;
            }
            if let Some(thing) = own.mark.and_then(|kind| level::thing(self.world, kind)) {
                let mark = Material { color: thing.color, roughness: 0.8, ..Material::default() };
                self.block("mark", at + Vec3::UP * 0.015, vec3(1.3, 0.1, 1.3), mark)?;
                let ghost = self.put(
                    &format!("ghost-{cell}"),
                    &thing.prefab,
                    at + Vec3::UP * 0.02,
                    thing.turn,
                    Vec3::ONE * thing.size,
                )?;
                self.fade(ghost);
            }
        }
        Ok(())
    }
    /// A low wall between two rooms. It goes on to each neighbour that is a wall or a door.
    fn inner(&mut self, x: usize, y: usize) -> Result<()> {
        let goes = |x: usize, y: usize| f64::from(u8::from(matches!(self.level.letter(x, y), '#' | ')' | ']' | '}')));
        let (left, right, back, front) = (goes(x - 1, y), goes(x + 1, y), goes(x, y - 1), goes(x, y + 1));
        let at = self.middle(x as f64, y as f64) + Vec3::UP * LOW;
        let half = (CELL - WALL) / 2.;
        for (shift, size) in [
            (vec3((right - left) * half / 2., 0., 0.), vec3(WALL + (left + right) * half, LOW, WALL)),
            (vec3(0., 0., (front - back) * half / 2.), vec3(WALL, LOW - 0.002, WALL + (back + front) * half)),
        ] {
            self.block("wall", at + shift, size, trim())?;
        }
        Ok(())
    }
    /// What will stand here, like a breath of it.
    fn fade(&mut self, ghost: Entity) {
        let color = Color::hex(0xffffff48);
        let glass = Material { color, finish: agentengine_game::Finish::Glass, shadow: false, ..Material::default() };
        self.world.remove::<Light>(ghost);
        if self.world.has::<Mesh>(ghost) {
            self.world.insert(ghost, glass);
        }
        for part in self.world.children(ghost).to_vec() {
            self.fade(part);
        }
    }

    /// Three high walls, and a low one in front, so that one sees everything.
    fn walls(&mut self) -> Result<()> {
        let ((x, z), wide) = (self.half(), self.plan.size().0);
        self.block("wall", vec3(0., 0.3, z + WALL / 2.), vec3(2. * (x + WALL), 0.7, WALL), trim())?;
        for side in [-1., 1.] {
            let at = vec3(side * (x + WALL / 2.), 0., 0.);
            self.wall("", at, 90. * side, 2. * z)?;
            self.block("wall", at + vec3(0., HIGH + 0.02, z), vec3(WALL + 0.06, HIGH + 0.3, 0.1), trim())?;
        }
        // Behind, something hangs on each two cells, but not above tall furniture.
        for (i, x) in (1..wide - 1).step_by(2).enumerate() {
            let long = (wide - 1 - x).min(2);
            let is_tall =
                |x: usize| self.room.heavy.get(&self.level.letter(x, 1).to_string()).is_some_and(|one| one.tall);
            let hang = self
                .room
                .hang
                .get(i % self.room.hang.len().max(1))
                .filter(|_| long == 2 && !is_tall(x) && !is_tall(x + 1));
            let hang = hang.cloned().unwrap_or_default();
            let at = vec3(self.middle(x as f64 + long as f64 / 2. - 0.5, 0.).x(), 0., -z - WALL / 2.);
            self.wall(&hang, at, 180., long as f64 * CELL)?;
            if !hang.is_empty() && hang != "home/window" {
                self.put("hangs", &hang, at + vec3(0., 1.45, WALL / 2.), 180., Vec3::ONE)?;
            }
        }
        Ok(())
    }
    /// One piece of a high wall, so many metres long. It looks to -Z, and its model is 3 metres long and high.
    fn wall(&mut self, prefab: &str, at: Vec3, turn: f64, long: f64) -> Result<()> {
        let (thick, high) = (WALL + 0.06, 0.06);
        let size = if turn == 180. { vec3(long, high, thick) } else { vec3(thick, high, long) };
        self.block("wall", at + Vec3::UP * (HIGH + 0.05), size, trim())?;
        let prefab = if prefab == "home/window" { prefab } else { "puzzle/wall" };
        let wall = self.put("wall", prefab, at, turn, vec3(long / 3., HIGH / 3., 1.))?;
        self.world.insert(wall, Look { texture: Some(self.room.walls.clone()), ..Look::default() });
        Ok(())
    }

    /// What grows around the house: always the same for a level.
    fn garden(&mut self) -> Result<()> {
        let (wide, high) = (i32::from(self.plan.wide), self.plan.size().1 as i32);
        let mut dice = Random::new(self.level.title.len() as u64 * 31 + wide as u64);
        for (x, y) in (-4..high + 2).flat_map(|y| (-6..wide + 6).map(move |x| (x, y))) {
            let near = x >= 0 && x < wide && y >= 0 && y < high;
            let (far, side) = (y < -1, x < -1 || x > wide);
            if near || !dice.chance(if far { 0.4 } else { 0.22 }) {
                continue;
            }
            let from = if (far || side && y < high / 2) && dice.chance(0.5) { &self.room.high } else { &self.room.low };
            if from.is_empty() {
                continue;
            }
            let prefab = dice.pick(from).cloned().unwrap_or_default();
            let at = self.middle(f64::from(x) + dice.range(-0.3, 0.3), f64::from(y) + dice.range(-0.3, 0.3));
            let grown = self.put(
                "garden",
                &prefab,
                at - Vec3::UP * 0.4,
                dice.range(0., 360.),
                Vec3::ONE * dice.range(0.8, 1.15),
            )?;
            if !self.room.season.is_empty() {
                self.world.insert(
                    grown,
                    Look { texture: Some(format!("textures/nature/{}.webp", self.room.season)), ..Look::default() },
                );
            }
        }
        Ok(())
    }

    fn heavy(&mut self) -> Result<()> {
        let (wide, high) = self.plan.size();
        for (x, y) in (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))) {
            let letter = self.level.letter(x, y);
            if letter == 'z' {
                self.put("dog", "puzzle/dog", self.middle(x as f64, y as f64), 0., Vec3::ONE)?;
                if let Some(dog) = self.animator("dog.body") {
                    dog.play("die", 0.);
                }
            }
            let Some(own) = self.room.heavy.get(&letter.to_string()).cloned() else { continue };
            // Of its cells the first one counts.
            if (0..own.wide).any(|i| i > 0 && self.level.letter(x - i, y) == letter)
                || (1..own.deep).any(|i| self.level.letter(x, y - i) == letter)
            {
                continue;
            }
            let at = self.middle(x as f64 + (own.wide - 1) as f64 / 2., y as f64 + (own.deep - 1) as f64 / 2.);
            self.put("heavy", &own.prefab, at, own.turn, Vec3::ONE * own.size)?;
        }
        Ok(())
    }

    fn movable(&mut self, now: &Now) -> Result<()> {
        for (i, at) in now.robots.iter().enumerate() {
            let prefab = if i == 0 { "puzzle/robot" } else { "puzzle/mirror" };
            let name = show::name(Who::Robot(i));
            self.put(&name, prefab, place(self.plan, *at), 180., Vec3::ONE)?;
        }
        for (i, (at, kind)) in now.things.iter().zip(&self.plan.kinds).enumerate() {
            let Some(thing) = level::thing(self.world, *kind) else { continue };
            let who = self.put(
                &show::name(Who::Thing(i)),
                &thing.prefab,
                place(self.plan, *at),
                thing.turn,
                Vec3::ONE * thing.size,
            )?;
            self.world.insert(who, OnGrid { turns: false, hop: 0., ..OnGrid::default() });
        }
        for (i, at) in now.rugs.iter().enumerate() {
            self.put(&show::name(Who::Rug(i)), "puzzle/rug", place(self.plan, *at), 0., Vec3::ONE)?;
        }
        grid::settle(self.world);
        Ok(())
    }
}

/// The frames of all walls.
fn trim() -> Material {
    Material { color: Color::hex(0xf4ede2ff), roughness: 0.7, ..Material::default() }
}
