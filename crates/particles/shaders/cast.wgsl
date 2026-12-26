// The shadow of the particles. A light looks at them, and a pixel says how much of it they take, and where. This takes
// the place of `eye.wgsl` and of `scene.wgsl`. All about the light is in `show.more`:
//   0 to 2   the axes of the world in its view. Behind them: one over half of its width, the same for its height, and
//            how much of a mesh counts, because a closed one is hit twice
//   3        zero and scale of the depth, the width of a texel, and the distance where the shadows of a lamp begin
//   4        the camera of the picture in its view, and 1 for the sun, whose light is parallel
#include "include/smoke_map.wgsl"

// Of the particle that is worked out: half of its smaller width, and the part of its area that it had before it was made
// as large as a texel.
var<private> REACH: f32 = 1e9;
var<private> PART: f32 = 1.0;

fn is_parallel() -> bool {
    return show.more[4].w != 0.0;
}
// There is no list for each light, so all places of the emitter come here.
fn item(instance: u32) -> u32 {
    return instance;
}
fn exists(p: Particle) -> bool {
    let age = age_now(p, show.back);
    return p.life > 0.0 && age >= 0.0 && age < p.life + select(0.0, kind.linger, show.part == DRAW_TRAIL);
}
fn on_screen(view: vec3f) -> vec4f {
    let at = view.xy * vec2f(show.more[0].w, show.more[1].w);
    // The depth is only a color here. Nothing but the back of a lamp is cut away.
    return select(vec4f(at, -0.5 * view.z, -view.z), vec4f(at, 0.5, 1.0), is_parallel());
}
fn to_eye(view: vec3f) -> vec3f {
    return select(unit(-view, vec3f(0.0, 0.0, 1.0)), vec3f(0.0, 0.0, 1.0), is_parallel());
}
// Towards the lamp and not flat in the map, so that two faces of a cube show the same.
fn faces_eye(center: vec3f) -> mat2x3f {
    let back = to_eye(center);
    let right = unit(cross(vec3f(0.0, 1.0, 0.0), back), vec3f(1.0, 0.0, 0.0));
    return mat2x3f(right, cross(back, right));
}
fn world_axis(i: u32) -> vec3f {
    return show.more[i].xyz;
}
// What the camera does not show because it is far away has no shadow. One that it is in has, or the shadow would go when
// somebody walks through the smoke.
fn fade_at(view: vec3f) -> f32 {
    if kind.fade.w <= 0.0 {
        return 1.0;
    }
    let d = distance(view, show.more[4].xyz);
    return 1.0 - smoothstep(kind.fade.z, max(kind.fade.w, kind.fade.z + 1e-4), d);
}
// At least a texel to each side, and thinner by as much. Otherwise small ones would come and go between the pixels.
fn wide(half: f32, center: vec3f) -> f32 {
    let least = show.more[3].z * select(max(-center.z, 0.0), 1.0, is_parallel());
    let drawn = max(half, least);
    PART *= half / max(drawn, 1e-9);
    REACH = min(REACH, half);
    return drawn;
}

// In place of the light: the depth, how thick it is, and the part of it that counts.
fn lamps_at(point: vec3f, normal: vec3f) -> vec3f {
    var reach = REACH;
    var part = PART;
    if kind.draw == DRAW_MESH && show.part != DRAW_TRAIL {
        // Its shape says how thick it is, and it is as much too large in both directions.
        reach = 0.0;
        part *= part;
    }
    if !is_parallel() {
        // Smoke with the lamp in it is around the light and not before it.
        part *= smoothstep(0.5, 1.5, length(point) / max(reach, show.more[3].w));
    }
    return vec3f(point.z, reach, part);
}
fn sun_way() -> vec3f {
    return vec3f(0.0, 0.0, 1.0);
}
fn lit_color(color: vec3f, normal: vec3f, point: vec3f, glow: vec3f, inside: f32, hard: bool, radius: f32) -> vec3f {
    return color;
}
fn fogged(color: vec3f, point: vec3f, adds: bool) -> vec3f {
    return color;
}
fn aired(color: vec4f, point: vec3f) -> vec4f {
    return color;
}
fn into_scene(color: vec4f, shines: bool) -> vec4f {
    return color;
}
@fragment
fn fs_cast(in: Seen) -> @location(0) vec4f {
    let covers = saturate(in.color.a * texel(in).a) * in.glow.z * kind.shadow;
    let depth = (show.more[3].x + in.glow.x) * show.more[3].y;
    let held = smoke_held(1.0 - covers, depth, in.glow.y * show.more[3].y);
    return held * select(1.0, show.more[2].w, kind.draw == DRAW_MESH && show.part != DRAW_TRAIL);
}
