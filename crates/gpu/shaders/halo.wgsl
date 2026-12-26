//! pass=screen
// What shines, alone and blurred, for the halo of `grade.wgsl`. Each level has half the size of the one before.
#include "include/range.wgsl"
#include "include/shine.wgsl"
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smooth_clamp: sampler;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Sixteen pixels around the middle of four. Each is asked by itself, before anything is blurred: so a light that is
// only a few pixels wide stays. Beyond the edge the picture goes on as in a mirror.
@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(source)) - 1;
    let start = vec2i(at.xy) * 2 - 1;
    var weights = array(0.125, 0.375, 0.375, 0.125);
    var sum = vec3f(0.0);
    for (var i = 0; i < 16; i++) {
        let step = vec2i(i & 3, i >> 2u);
        let color = glare_color(textureLoad(source, clamp(last - abs(last - abs(start + step)), vec2i(0), last), 0).rgb);
        sum += color * shine(color) * weights[step.x] * weights[step.y];
    }
    return vec4f(sum, 1.0);
}

// The same sixteen with the same weights, as four samples between them.
@fragment
fn fs_next(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(source));
    let a = (at.xy * 2.0 - 0.75) / size;
    let b = (at.xy * 2.0 + 0.75) / size;
    return 0.25 * (textureSampleLevel(source, smooth_clamp, a, 0.0) + textureSampleLevel(source, smooth_clamp, b, 0.0)
        + textureSampleLevel(source, smooth_clamp, vec2f(a.x, b.y), 0.0)
        + textureSampleLevel(source, smooth_clamp, vec2f(b.x, a.y), 0.0));
}
