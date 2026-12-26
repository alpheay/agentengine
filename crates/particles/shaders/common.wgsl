// What the shaders of the particles share. The same structs are in src/layout.rs.

struct Particle {
    position: vec3f,
    // Seconds since birth. It goes on after death, so that a tail can follow.
    age: f32,
    velocity: vec3f,
    // Seconds from birth to death, or 0 for a place that was never used.
    life: f32,
    // The way of the last step, for pictures between two steps.
    moved: vec3f,
    angle: f32,
    number: u32,
    // How often its place was used before.
    lap: u32,
    flags: u32,
    // Metres that the emitter had moved at its birth, for ribbons.
    along: f32,
}
// What happened in the last step.
const BORN = 1u;
const DIED = 2u;
const HIT = 4u;
const EVENTS = 7u;
// It touched something at some time, it touches something now, and it did not die of age.
const TOUCHED = 8u;
const RESTS = 16u;
const KILLED = 32u;

// One emitter of an effect at one entity. Lengths and times contain the scale of the entity.
struct Kind {
    start: u32, capacity: u32, parent: u32, parent_capacity: u32,
    // Particles for each event of the parent, or 0 without one. Then how many laps of the parent are kept.
    each: u32, laps: u32, seed: u32, flags: u32,
    form: u32, draw: u32, event: u32, play: u32,
    points: u32, point_count: u32, surface: u32, surface_count: u32,
    colors: u32, linger: f32, interval: f32, scale: f32,
    shape: vec4f,
    offset: vec3f, chance: f32,
    direction: vec3f, spread: f32,
    life: vec2f, speed: vec2f,
    size: vec2f, angle: vec2f,
    spin: vec2f, gravity: f32, drag: f32,
    velocity: vec3f, inherit: f32,
    swirl: f32, swirl_scale: f32, turn: f32, outwards: f32,
    bounce: f32, friction: f32, radius: f32, by_speed: f32,
    pulls: array<vec4f, 4>,
    pull_strength: vec4f,
    swallow: vec4f,
    tint: vec4f,
    trail_end: vec4f,
    trail_width: f32, aspect: f32, soft: f32, tile: f32,
    sheet: vec4f,
    fade: vec4f,
    table: u32, pass_on: f32, largest: f32, pull_count: u32,
    alpha: vec2f, shadow: f32, spare: f32,
    pad: array<vec4f, 5>,
}
const LOCAL = 1u;
const FLAT = 2u;
const LIT = 4u;
const SMOOTH = 8u;
const ADD = 16u;
const PREMULTIPLIED = 32u;
const SOLID = 64u;
const COLLIDES = 128u;
const DEPTH = 256u;
const DIES = 512u;
const TAPER = 1024u;
const SHELL = 2048u;
const OUTWARDS = 4096u;
const BETWEEN = 8192u;

const DRAW_BILLBOARD = 0u;
const DRAW_STRETCHED = 1u;
const DRAW_HORIZONTAL = 2u;
const DRAW_VERTICAL = 3u;
const DRAW_MESH = 4u;
const DRAW_RIBBON = 5u;
const DRAW_TRAIL = 7u;

const PLAY_OVER_LIFE = 0u;
const PLAY_LOOP = 1u;

const FULL_TURN: f32 = 6.28318530717959;

// Mark Jarzynski and Marc Olano, "Hash Functions for GPU Rendering", 2020.
fn scramble(begin: vec3u) -> vec3u {
    var v = begin * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3u(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}
// Three numbers from 0 to 1 that belong to a particle. Each use has a channel of its own.
fn random(number: u32, seed: u32, channel: u32) -> vec3f {
    return vec3f(scramble(vec3u(number, seed, channel)) >> vec3u(8u)) * (1.0 / 16777216.0);
}
const CHANNEL_LIFE = 0u;    // lifetime, size, angle
const CHANNEL_MOTION = 1u;  // speed, spin, colour
const CHANNEL_PLACE = 2u;
const CHANNEL_WAY = 3u;
const CHANNEL_LOOK = 4u;    // picture, axis
const CHANNEL_CHANCE = 5u;

// The rows of a table: up to 8 colours at birth, then colour and motion over life in pairs.
const SAMPLES = 128u;
const PALETTE = 8u;

fn about(direction: vec3f) -> mat3x3f {
    let other = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(direction.x) > 0.7);
    let side = normalize(cross(other, direction));
    return mat3x3f(side, cross(direction, side), direction);
}
fn turned(v: vec3f, axis: vec3f, angle: f32) -> vec3f {
    let c = cos(angle);
    let s = sin(angle);
    return v * c + cross(axis, v) * s + axis * (dot(axis, v) * (1.0 - c));
}
fn rows_point(rows: array<vec4f, 3>, p: vec3f) -> vec3f {
    let q = vec4f(p, 1.0);
    return vec3f(dot(rows[0], q), dot(rows[1], q), dot(rows[2], q));
}
fn rows_turn(rows: array<vec4f, 3>, v: vec3f) -> vec3f {
    return vec3f(dot(rows[0].xyz, v), dot(rows[1].xyz, v), dot(rows[2].xyz, v));
}

// One emitter in one picture.
struct Show {
    // From the simulation to the view.
    place: array<vec4f, 3>,
    // The picture shows this many seconds before the end of the last step.
    back: f32, step: f32, kind: u32, lamps: u32,
    // Its blocks among all of this picture, and its part of the order.
    counts: u32, blocks: u32, index: u32, part: u32,
    // Depth to a number for sorting, or 0 where the order does not matter.
    nearest: f32, per_metre: f32, vertices: u32, first_vertex: u32,
    tally: u32, tally_blocks: u32, sorted: u32, pad: u32,
    // And from the simulation to the world.
    world: array<vec4f, 3>,
    // About a light that casts their shadow, see `cast.wgsl`.
    more: array<vec4f, 6>,
}
struct Eye {
    // From the world, relative to where the picture has its zero, to the view, and from there to the screen.
    view: mat4x4f,
    clip: mat4x4f,
    // Four sides of what is seen, in the view.
    sides: array<vec4f, 4>,
    size: vec2f, plane: u32, nearest: f32,
}

// How much of its last step a particle still has before it in this picture, and its age then.
fn age_now(p: Particle, back: f32) -> f32 {
    return p.age - back;
}
fn position_now(p: Particle, back: f32, step: f32) -> vec3f {
    let end = min(p.age, p.life);
    let begin = max(p.age - step, 0.0);
    let left = clamp((end - (p.age - back)) / max(end - begin, 1e-9), 0.0, 1.0);
    return p.position - p.moved * left;
}
