//! The structs of `shaders/common.wgsl` and `shaders/step.wgsl`, and the text of the shaders.
use bytemuck::{Pod, Zeroable};

pub(crate) type Rows = [[f32; 4]; 3];

#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Kind {
    pub start: u32,
    pub capacity: u32,
    pub parent: u32,
    pub parent_capacity: u32,
    pub each: u32,
    pub laps: u32,
    pub seed: u32,
    pub flags: u32,
    pub form: u32,
    pub draw: u32,
    pub event: u32,
    pub play: u32,
    pub points: u32,
    pub point_count: u32,
    pub surface: u32,
    pub surface_count: u32,
    pub colors: u32,
    pub linger: f32,
    pub interval: f32,
    pub scale: f32,
    pub shape: [f32; 4],
    pub offset: [f32; 3],
    pub chance: f32,
    pub direction: [f32; 3],
    pub spread: f32,
    pub life: [f32; 2],
    pub speed: [f32; 2],
    pub size: [f32; 2],
    pub angle: [f32; 2],
    pub spin: [f32; 2],
    pub gravity: f32,
    pub drag: f32,
    pub velocity: [f32; 3],
    pub inherit: f32,
    pub swirl: f32,
    pub swirl_scale: f32,
    pub turn: f32,
    pub outwards: f32,
    pub bounce: f32,
    pub friction: f32,
    pub radius: f32,
    pub by_speed: f32,
    pub pulls: [[f32; 4]; 4],
    pub pull_strength: [f32; 4],
    pub swallow: [f32; 4],
    pub tint: [f32; 4],
    pub trail_end: [f32; 4],
    pub trail_width: f32,
    pub aspect: f32,
    pub soft: f32,
    pub tile: f32,
    pub sheet: [f32; 4],
    pub fade: [f32; 4],
    pub table: u32,
    pub pass_on: f32,
    pub largest: f32,
    pub pull_count: u32,
    pub alpha: [f32; 2],
    pub shadow: f32,
    pub spare: f32,
    pub pad: [[f32; 4]; 5],
}
// One stride serves both a list in storage and a uniform with an offset.
const _: () = assert!(size_of::<Kind>() == 512);

pub(crate) mod flag {
    pub const LOCAL: u32 = 1;
    pub const FLAT: u32 = 2;
    pub const LIT: u32 = 4;
    pub const SMOOTH: u32 = 8;
    pub const ADD: u32 = 16;
    pub const PREMULTIPLIED: u32 = 32;
    pub const SOLID: u32 = 64;
    pub const COLLIDES: u32 = 128;
    pub const DEPTH: u32 = 256;
    pub const DIES: u32 = 512;
    pub const TAPER: u32 = 1024;
    pub const SHELL: u32 = 2048;
    pub const OUTWARDS: u32 = 4096;
    pub const BETWEEN: u32 = 8192;
}
pub(crate) const RIBBON: u32 = 5;
pub(crate) const TRAIL: u32 = 7;

/// Bytes of a `Particle`, and as many of them as one workgroup takes.
pub(crate) const PARTICLE: u64 = 64;
pub(crate) const BLOCK: u32 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Step {
    pub to: Rows,
    pub from: Rows,
    pub first: u32,
    pub first_slot: u32,
    pub lap: u32,
    pub runs: u32,
    pub by_time: u32,
    pub by_metre: u32,
    pub burst: u32,
    pub planes_used: u32,
    pub time_begin: f32,
    pub time_step: f32,
    pub metre_begin: f32,
    pub metre_step: f32,
    pub burst_at: f32,
    pub dt: f32,
    pub along: f32,
    pub along_step: f32,
    pub down: [f32; 4],
    pub wind: [f32; 4],
    pub noise: [f32; 4],
    pub shift: [f32; 4],
    pub planes: [[f32; 4]; 4],
    pub seen: Rows,
    pub pad: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Show {
    pub place: Rows,
    pub back: f32,
    pub step: f32,
    pub kind: u32,
    pub lamps: u32,
    pub counts: u32,
    pub blocks: u32,
    pub index: u32,
    pub part: u32,
    pub nearest: f32,
    pub per_metre: f32,
    pub vertices: u32,
    pub first_vertex: u32,
    pub tally: u32,
    pub tally_blocks: u32,
    pub sorted: u32,
    pub pad: u32,
    pub world: Rows,
    pub more: [[f32; 4]; 6],
}
const _: () = assert!(size_of::<Show>() == 256);

#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Eye {
    pub view: [[f32; 4]; 4],
    pub clip: [[f32; 4]; 4],
    pub sides: [[f32; 4]; 4],
    pub size: [f32; 2],
    pub plane: u32,
    pub nearest: f32,
}
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Seen {
    pub view: [[f32; 4]; 4],
    pub clip: [[f32; 4]; 4],
    pub size: [f32; 2],
    pub exists: u32,
    pub pad: u32,
}
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
#[repr(C)]
pub(crate) struct Job {
    pub first: u32,
    pub count: u32,
    pub input: u32,
    pub output: u32,
    pub heads: u32,
    pub shift: u32,
    pub tally: u32,
    pub pad: u32,
}

const OWN: &[(&str, &str)] = &[
    ("common.wgsl", include_str!("../shaders/common.wgsl")),
    ("step.wgsl", include_str!("../shaders/step.wgsl")),
    ("order.wgsl", include_str!("../shaders/order.wgsl")),
    ("measure.wgsl", include_str!("../shaders/measure.wgsl")),
    ("draw.wgsl", include_str!("../shaders/draw.wgsl")),
    ("eye.wgsl", include_str!("../shaders/eye.wgsl")),
    ("cast.wgsl", include_str!("../shaders/cast.wgsl")),
    ("hard.wgsl", include_str!("../shaders/hard.wgsl")),
    ("soft.wgsl", include_str!("../shaders/soft.wgsl")),
    ("half.wgsl", include_str!("../shaders/half.wgsl")),
    ("near.wgsl", include_str!("../shaders/near.wgsl")),
    ("scene.wgsl", include_str!("../shaders/scene.wgsl")),
    ("flat.wgsl", include_str!("../shaders/flat.wgsl")),
];

/// Put shaders together with what they include, each file once.
pub(crate) fn shader(names: &[&'static str]) -> String {
    fn add(name: &str, seen: &mut Vec<String>, text: &mut String) {
        if seen.iter().any(|s| s == name) {
            return;
        }
        seen.push(name.into());
        let own = OWN.iter().find(|(own, _)| *own == name).map(|(_, source)| *source);
        let source = own.or_else(|| agentengine_gpu::library(name)).unwrap_or_default();
        for line in source.lines() {
            match line.trim().strip_prefix("#include \"").and_then(|s| s.strip_suffix('"')) {
                // Files in the include folder of the engine name each other without it.
                Some(file) if name.starts_with("include/") => add(&format!("include/{file}"), seen, text),
                Some(file) => add(file, seen, text),
                None => {
                    text.push_str(line);
                    text.push('\n');
                }
            }
        }
    }
    let (mut seen, mut text) = (Vec::new(), String::new());
    names.iter().for_each(|name| add(name, &mut seen, &mut text));
    text
}
