// The streak behind a blade, or a line behind the tip of a wing. Its corners know only their number, the places come
// with the material, see `trail.rs` of agentengine-game.
#include "include/spatial.wgsl"

struct Material {
    // From the head to the end: one side, and the other with how much is seen there.
    hand: array<vec4f, 49>,
    tip: array<vec4f, 49>,
    color: vec4f,
    // Above 0 for a line that turns its broad side to the eye.
    width: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

const FOG = true;
const LAST = 48;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    // From the head to the end, and from the hand to the tip.
    @location(2) at: vec2f,
    @location(3) strength: f32,
}

fn in_view(i: i32) -> vec3f {
    return (MODELVIEW_MATRIX * vec4f(materials[MATERIAL].tip[clamp(i, 0, LAST)].xyz, 1.0)).xyz;
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    let i = i32(in.position.x + 0.5);
    let side = in.position.y;
    let tip = materials[MATERIAL].tip[i];
    let width = materials[MATERIAL].width;
    if width > 0.0 {
        VERTEX = in_view(i);
        let across = cross(in_view(i + 1) - in_view(i - 1), VERTEX);
        let long = length(across);
        VERTEX += across * (side - 0.5) * width / max(long, 1e-6);
    } else {
        VERTEX = (MODELVIEW_MATRIX * vec4f(mix(materials[MATERIAL].hand[i].xyz, tip.xyz, side), 1.0)).xyz;
    }
    return Varyings(clip_position(), DRAW, VERTEX, vec2f(f32(i) / f32(LAST), side), tip.w);
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let m = materials[MATERIAL];
    let left = 1.0 - in.at.x;
    var seen: f32;
    var core: f32;
    if m.width > 0.0 {
        // Thinner to its end, and soft on both sides.
        let away = abs(in.at.y * 2.0 - 1.0);
        let thin = mix(0.25, 1.0, left);
        seen = (1.0 - smoothstep(0.0, thin, away)) * left * smoothstep(0.0, 0.04, in.at.x);
        core = 0.0;
    } else {
        // Behind the blade it begins at the hand, and its end is a thin line at the tip.
        let across = in.at.y;
        let inner = 0.96 * (1.0 - pow(left, 1.3));
        let body = smoothstep(inner, inner + 0.75 * (1.0 - inner), across);
        let rim = 1.0 - smoothstep(0.93, 1.0, across);
        let line = (across - 0.87) / 0.07;
        core = exp(-line * line) * left;
        seen = saturate(body * 0.8 + core * 0.5) * rim * pow(left, 1.25);
    }
    // Hot where it is newest and fastest.
    ALBEDO = mix(m.color.rgb, vec3f(1.0), 0.5 * core);
    ALPHA = saturate(m.color.a * in.strength * seen);
    return unlit();
}
