//! pass=sky
// Two colors above the horizon, one below it, and the disc of a sun.
#include "include/sky.wgsl"

struct Material {
    top: vec4f,
    horizon: vec4f,
    ground: vec4f,
    sun_color: vec4f,
    // Points to the sun, in the world.
    sun: vec3f,
    // Of the disc, in radians.
    sun_radius: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

fn sky() {
    let m = materials[MATERIAL];
    let up = EYEDIR.y;
    COLOR = mix(m.horizon.rgb, m.top.rgb, pow(clamp(up, 0.0, 1.0), 0.45));
    COLOR = mix(COLOR, m.ground.rgb, smoothstep(0.0, 0.03, -up));
    let angle = acos(clamp(dot(EYEDIR, normalize(m.sun)), -1.0, 1.0));
    let disc = 1.0 - smoothstep(m.sun_radius * 0.9, m.sun_radius, angle);
    let glow = 0.25 * exp(-angle * 7.0);
    COLOR += m.sun_color.rgb * (disc + glow) * step(0.0, up);
}
