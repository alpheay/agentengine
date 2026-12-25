//! Tells how far the feet of a figure slide over the ground, in all directions and speeds, and when it turns, starts
//! and stops. For a graph whose states have a `pace`.
//!
//! `cargo run --release -p agentengine-animation --example slide -- GRAPH.toml MODEL.glb [CLIPS.glb ...]`
use agentengine_animation::{Animator, Feet, Library, animate, plant_feet};
use agentengine_assets::{Model, read_gltf};
use agentengine_core::math::real;
use agentengine_core::{Fault, Quat, Result, Vec3};
use agentengine_world::{Entity, Transform, World};
use std::path::Path;

const STEP: f64 = 1.0 / 60.0;

fn read(path: &str) -> Result<Model> {
    let bytes = std::fs::read(path).map_err(|e| Fault::from(e).at(path, 0))?;
    let folder = Path::new(path).parent().unwrap_or(Path::new("")).to_owned();
    Ok(read_gltf(path, &bytes, |file| std::fs::read(folder.join(file)).ok())?.model)
}

/// One figure that is pushed around.
struct Walk<'a> {
    library: &'a Library,
    world: World,
    figure: Entity,
    toes: [String; 2],
    /// Where both toes were, and how far each has slid since it came down.
    last: [Vec3; 2],
    slid: [f64; 2],
    /// Metres that low feet have slid, the furthest in one step, and metres that the figure went.
    sum: f64,
    most: f64,
    way: f64,
}

impl<'a> Walk<'a> {
    fn new(library: &'a Library, stay: bool) -> Self {
        let mut world = World::new();
        let figure = world.spawn("figure");
        let animator = Animator::with_graph("figure", "graph");
        world.with(figure, Transform::default()).with(figure, animator).with(figure, Feet { stay, ..Feet::default() });
        let skeleton = &library.rig("figure").expect("it was added").skeleton;
        let toe = |side: &str| {
            let find = |part: &str| {
                skeleton
                    .bones
                    .iter()
                    .find(|bone| bone.name.to_lowercase().replace(['.', '_'], "") == format!("{part}{side}"))
            };
            find("toes").or(find("toe")).or(find("foot")).map(|bone| bone.name.clone()).unwrap_or_default()
        };
        let toes = [toe("l"), toe("r")];
        Self { library, world, figure, toes, last: [Vec3::ZERO; 2], slid: [0.0; 2], sum: 0.0, most: 0.0, way: 0.0 }
    }

    /// `velocity` is to the right and to the front, in metres per second, and `turn` to the left in degrees per second.
    fn run(&mut self, seconds: f64, velocity: [f64; 2], turn: f64, count: bool) {
        for _ in 0..(seconds / STEP).round() as usize {
            let place = self.world.get_mut::<Transform>(self.figure).expect("it has one");
            place.rotation =
                (Quat::from_axis_angle(Vec3::UP, (turn * STEP).to_radians()) * place.rotation).normalized();
            let way = place.rotation * Vec3::new(velocity[0] as f32, 0.0, -velocity[1] as f32);
            place.position += way * STEP;
            let animator = self.world.get_mut::<Animator>(self.figure).expect("it has one");
            let speed = velocity[0].hypot(velocity[1]);
            for (name, value) in [("side", velocity[0]), ("ahead", velocity[1]), ("speed", speed), ("turning", turn)] {
                if self.library.graph("graph").is_some_and(|graph| graph.parameters.contains_key(name)) {
                    animator.set(name, value);
                }
            }
            animate(&mut self.world, self.library, STEP);
            plant_feet(&mut self.world, self.library, STEP, |_, from, _| {
                Some((Vec3::new(from.x, 0.0, from.z), Vec3::UP))
            });
            for (i, toe) in self.toes.iter().enumerate() {
                let rest = self.library.rig("figure").expect("it was added");
                let rest = rest.skeleton.rest.places(&rest.skeleton)[rest.skeleton.find(toe).unwrap_or(0)].origin.y;
                let Some(now) = self.library.bone(&self.world, self.figure, toe) else { continue };
                let gone = now.origin - self.last[i];
                let slid = gone.x().hypot(gone.z());
                if now.origin.y < rest + 0.012 && count {
                    self.slid[i] += slid;
                    self.sum += slid;
                } else {
                    self.slid[i] = 0.0;
                }
                self.most = self.most.max(self.slid[i]);
                self.last[i] = now.origin;
            }
            self.way += if count { speed * STEP } else { 0.0 };
        }
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [graph, model, clips @ ..] = &arguments[..] else {
        return Err(Fault::new("say what to look at").fix("`slide GRAPH.toml MODEL.glb [CLIPS.glb ...]`"));
    };
    let mut library = Library::new();
    library
        .add("figure", &if model == "mannequin" { agentengine_animation::mannequin().clone() } else { read(model)? });
    let text = std::fs::read_to_string(graph).map_err(|e| Fault::from(e).at(graph, 0))?;
    library.add_graph("graph", graph, &text).map_err(|mut faults| faults.remove(0))?;
    let files = library.graph("graph").map(|graph| graph.clips_from.0.clone()).unwrap_or_default();
    for (name, path) in files.iter().zip(clips) {
        library.share_clips(name, &read(path)?);
    }
    library.check("figure", "graph").map_err(|mut faults| faults.remove(0))?;
    let aside = library.graph("graph").is_some_and(|graph| graph.parameters.contains_key("side"));

    println!("millimetres that a low foot slides for each metre of the way, and the most within one step");
    let angles: Vec<i32> = if aside { (0..12).map(|i| i * 30).collect() } else { vec![0] };
    for stay in [false, true] {
        println!("\n{}", if stay { "with `feet.stay`" } else { "clips alone" });
        println!("degrees to the right: {}", angles.iter().map(|a| format!("{a:>10}")).collect::<String>());
        for speed in [0.5, 1.0, 1.5, 2.5, 3.5, 4.5] {
            let cells = angles.iter().map(|angle| {
                let (sin, cos) = (real::sin(f64::from(*angle).to_radians()), real::cos(f64::from(*angle).to_radians()));
                let mut walk = Walk::new(&library, stay);
                walk.run(1.0, [speed * sin, speed * cos], 0.0, false);
                walk.run(4.0, [speed * sin, speed * cos], 0.0, true);
                format!("{:>5.0} /{:>3.0}", 1000.0 * walk.sum / walk.way, 1000.0 * walk.most)
            });
            println!("{speed:>16} m/s    {}", cells.collect::<String>());
        }
        // Millimetres in all, since there is no way to compare with.
        let all = |runs: &[(f64, [f64; 2], f64)]| {
            let mut walk = Walk::new(&library, stay);
            walk.run(1.0, [0.0; 2], 0.0, false);
            runs.iter().for_each(|(seconds, velocity, turn)| walk.run(*seconds, *velocity, *turn, true));
            format!("{:.0} mm, at most {:.0} mm in a step", 1000.0 * walk.sum, 1000.0 * walk.most)
        };
        println!("turn by 180 degrees on the spot in 1 s: {}", all(&[(1.0, [0.0; 2], 180.0), (0.6, [0.0; 2], 0.0)]));
        println!(
            "turn by 180 degrees on the spot in 0.25 s: {}",
            all(&[(0.25, [0.0; 2], 720.0), (0.6, [0.0; 2], 0.0)])
        );
        println!("start, 1 s at 1.5 m/s, stop: {}", all(&[(1.0, [0.0, 1.5], 0.0), (1.0, [0.0; 2], 0.0)]));
        println!("start, 1 s at 3.3 m/s, stop: {}", all(&[(1.0, [0.0, 3.3], 0.0), (1.0, [0.0; 2], 0.0)]));
        println!("a circle at 1.5 m/s and 90 degrees/s, 4 s: {}", all(&[(4.0, [0.0, 1.5], 90.0)]));
    }
    Ok(())
}
