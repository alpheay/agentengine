//! pass=screen
// Blend a picture of half the size over the scene. Clouds are soft, but the
// ridges in front of them are not, so each pixel listens to those of its four
// neighbours that lie at its own distance.
#include "include/range.wgsl"
@group(0) @binding(0) var small: texture_2d<f32>;
@group(0) @binding(1) var depths: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Clamp before blending, just as the screen would when drawing directly.
fn premultiplied(at: vec2i) -> vec4f {
    if SCENE_LIGHT {
        let held = textureLoad(small, at, 0);
        let alpha = saturate(held.a);
        return vec4f(clamp(held.rgb, vec3f(0.0), vec3f(MOST_LIGHT)) * alpha, alpha);
    }
    let color = saturate(textureLoad(small, at, 0));
    return vec4f(color.rgb * color.a, color.a);
}

@fragment
fn fs(@builtin(position) clip: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(clip.xy);
    let here = textureLoad(depths, pixel, 0).r;
    let last = vec2i(textureDimensions(small)) - 1;
    // Each small pixel looked at the scene through the last pixel of its block.
    let first = (pixel - 1) >> vec2u(1u);
    let part = vec2f(pixel - 1 - first * 2) * 0.5;
    let lo = max(first, vec2i(0));
    let hi = min(first + 1, last);
    let a = lo;
    let b = vec2i(hi.x, lo.y);
    let c = vec2i(lo.x, hi.y);
    let d = hi;
    // All four depth reads are independent. Keep them together, then use
    // one lane per neighbour for the distance weights.
    let there = vec4f(textureLoad(depths, a * 2 + 1, 0).r,
                      textureLoad(depths, b * 2 + 1, 0).r,
                      textureLoad(depths, c * 2 + 1, 0).r,
                      textureLoad(depths, d * 2 + 1, 0).r);
    let share = vec4f(1.0 - part, part);
    let apart = abs(there - here) / max(there, vec4f(max(here, 1e-9)));
    let weight = (share.xzxz * share.yyww + 0.001) / (0.001 + apart * apart);
    let sum = premultiplied(a) * weight.x + premultiplied(b) * weight.y
            + premultiplied(c) * weight.z + premultiplied(d) * weight.w;
    return sum / (weight.x + weight.y + weight.z + weight.w);
}
