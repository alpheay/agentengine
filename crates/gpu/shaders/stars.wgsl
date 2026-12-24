//! pass=sky
// Black with stars and the disc of a sun.
#include "include/sky.wgsl"

struct Material {
    sun_color: vec4f,
    // Points to the sun, in the world.
    sun: vec3f,
    // Of the disc, in radians.
    sun_radius: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

fn hash(p: vec3f) -> vec3f {
    var q = fract(p * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

// At most one star in every cell of a grid around the eye.
fn stars(direction: vec3f, cells: f32, share: f32) -> vec3f {
    let at = direction * cells;
    let cell = floor(at);
    let random = hash(cell + 17.0);
    if random.x > share {
        return vec3f(0.0);
    }
    let place = normalize(cell + 0.3 + 0.4 * hash(cell + 71.0));
    let away = length(direction - place) * cells;
    let bright = pow(random.y, 3.0) * 0.9 + 0.12;
    let tint = mix(vec3f(0.75, 0.85, 1.0), vec3f(1.0, 0.88, 0.75), random.z);
    return tint * bright * (1.0 - smoothstep(0.04, 0.13, away));
}

fn sky() {
    let m = materials[MATERIAL];
    let angle = acos(clamp(dot(EYEDIR, normalize(m.sun)), -1.0, 1.0));
    let disc = 1.0 - smoothstep(m.sun_radius * 0.9, m.sun_radius, angle);
    let glow = 0.5 * exp(-angle * 18.0) + 0.06 * exp(-angle * 3.0);
    COLOR = vec3f(0.006, 0.008, 0.018) + m.sun_color.rgb * (disc + glow);
    if AT_CUBEMAP_PASS {
        // Stars would flicker in a mirror. A faint band of them keeps metal from being black.
        COLOR += vec3f(0.1, 0.13, 0.22) * smoothstep(0.5, 0.0, abs(dot(EYEDIR, vec3f(0.36, 0.8, -0.48))));
    } else {
        COLOR += stars(EYEDIR, 60.0, 0.3) + 0.5 * stars(EYEDIR.zxy, 130.0, 0.25);
    }
}
