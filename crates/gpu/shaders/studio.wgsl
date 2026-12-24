//! pass=sky
// A plain background. Only what mirrors sees the room around it: a bright ceiling, the soft light that makes
// the shadows, and a narrow one on the other side.
#include "include/sky.wgsl"

struct Material {
    background: vec4f,
    // Points to the light, in the world.
    sun: vec3f,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;

fn sky() {
    let m = materials[MATERIAL];
    COLOR = m.background.rgb;
    if AT_CUBEMAP_PASS {
        let up = EYEDIR.y;
        COLOR *= mix(0.34, 0.8, smoothstep(-0.4, 0.8, up));
        let sun = normalize(m.sun);
        COLOR += smoothstep(0.72, 0.86, dot(EYEDIR, sun)) * 0.7;
        let strip = normalize(vec3f(-sun.x, 0.0, -sun.z) + vec3f(0.0001, 0.0, 0.0));
        let beside = dot(normalize(vec3f(EYEDIR.x, 0.0001, EYEDIR.z)), strip);
        COLOR += smoothstep(0.9, 0.95, beside) * smoothstep(-0.1, 0.05, up) * smoothstep(0.75, 0.6, up) * 0.45;
    }
}
