//! pass=screen
// Light that spreads, for `include/bloom.wgsl`: the picture smaller and smaller, and then all sizes together again. Each
// level has half the size of the one before, and all steps together neither add light nor lose any.
#include "include/range.wgsl"
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smooth_clamp: sampler;

// Up to here light spreads as it is, and 16 is the core of a bulb. Of what is brighter less and less does, or a single
// pixel, where the sun meets an edge, would light up half of the picture and be gone a moment later.
const LIMIT: f32 = 16.0;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Sixteen texels around the middle of four, as four samples between them.
fn sixteen(a: vec2f, b: vec2f) -> vec3f {
    return 0.25 * (textureSampleLevel(source, smooth_clamp, a, 0.0).rgb
        + textureSampleLevel(source, smooth_clamp, b, 0.0).rgb
        + textureSampleLevel(source, smooth_clamp, vec2f(a.x, b.y), 0.0).rgb
        + textureSampleLevel(source, smooth_clamp, vec2f(b.x, a.y), 0.0).rgb);
}

// The first level of the picture. Beyond its edge it goes on as in a mirror, so that no light is lost there. The last
// number is the part of the light that spreads.
@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(source));
    let a = (at.xy * 2.0 - 0.75) / size;
    let b = (at.xy * 2.0 + 0.75) / size;
    let light = clamp(sixteen(1.0 - abs(1.0 - abs(a)), 1.0 - abs(1.0 - abs(b))), vec3f(0.0), vec3f(MOST_LIGHT));
    let peak = max(max(light.r, light.g), light.b);
    var part = 1.0;
    if peak > LIMIT {
        part = LIMIT * (1.0 + log(peak / LIMIT)) / peak;
    }
    return vec4f(light * part, part);
}

@fragment
fn fs_next(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(source));
    return vec4f(sixteen((at.xy * 2.0 - 0.75) / size, (at.xy * 2.0 + 0.75) / size), 1.0);
}

// The way back is the same filter turned around: a sample between four texels. The blending adds the level itself.
@fragment
fn fs_up(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureSampleLevel(source, smooth_clamp, at.xy * 0.5 / vec2f(textureDimensions(source)), 0.0);
}
