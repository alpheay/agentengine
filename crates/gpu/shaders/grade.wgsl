//! pass=post early=half
// The last step of a picture. This is the order of its parts, and the place for a new one:
//
// 1. Light, only in the range of the scene (`range.wgsl`). What spreads or hides light belongs here: fog in the air,
//    the blur of a lens or of motion, bloom. The target has the exposure of the view, and `exposure` here comes on top.
//    Bloom and the red of the film come from `include/bloom.wgsl`.
// 2. The curve makes sRGB of it, see `tone.wgsl`. From here on both ranges are the same, but for the exposure, which
//    the range of the display has after the glow.
// 3. Glow and halo, laid over what is not bright by itself. With bloom they rest: light spreads only once.
// 4. Contrast around the middle, saturation, the colors of the dark and the bright, and the vignette.
// 5. What belongs to the picture and not to the scene: a table of colors, then grain. Also only in the range of the scene.
#include "include/canvas.wgsl"
#include "include/early.wgsl"
#include "include/bloom.wgsl"
#include "include/noise.wgsl"

struct Material {
    exposure: f32,
    contrast: f32,
    saturation: f32,
    vignette: f32,
    glow: f32,
    // The brightness from which something glows.
    threshold: f32,
    dark: vec4f,
    bright: vec4f,
    halo: f32,
    // Where in a larger picture this one begins, and how large it is there.
    part: vec4f,
    grain: f32,
    // Another one has another grain.
    tick: f32,
    // Colors along a side of `lut`, or 0 without one.
    lut_size: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var lut: texture_3d<f32>;

fn bright(uv: vec2f, level: f32) -> vec3f {
    let color = glare_color(textureSampleLevel(scene_color_texture, linear_mipmap_clamp, uv, level).rgb);
    let peak = max(max(color.r, color.g), color.b);
    return color * smoothstep(materials[MATERIAL].threshold, 1.05, peak);
}
fn glow(uv: vec2f) -> vec3f {
    return (bright(uv, 1.5) + bright(uv, 3.0) + bright(uv, 4.5)) * materials[MATERIAL].glow / 3.0;
}
// A level of the bright parts without the squares that its few pixels would show: a spline from four samples.
fn even(uv: vec2f, level: i32) -> vec3f {
    let size = vec2f(textureDimensions(early_second, level));
    // The picture takes only a part of the level, see `halo.rs`.
    let at = uv * exp2(-1.0 - f32(level)) / frame.pixel - 0.5;
    let f = fract(at);
    let last = f * f * f / 6.0;
    let first = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let right = (1.0 + 3.0 * f + 3.0 * f * f - 3.0 * f * f * f) / 6.0 + last;
    let left = 1.0 - right;
    let a = (floor(at) + 0.5 - first / left) / size;
    let b = (floor(at) + 1.5 + last / right) / size;
    let l = f32(level);
    return textureSampleLevel(early_second, linear_mipmap_clamp, vec2f(a.x, a.y), l).rgb * left.x * left.y
        + textureSampleLevel(early_second, linear_mipmap_clamp, vec2f(b.x, a.y), l).rgb * right.x * left.y
        + textureSampleLevel(early_second, linear_mipmap_clamp, vec2f(a.x, b.y), l).rgb * left.x * right.y
        + textureSampleLevel(early_second, linear_mipmap_clamp, vec2f(b.x, b.y), l).rgb * right.x * right.y;
}
// It is as wide in every resolution: what lies between two levels is a mixture of both. The root of each gives a small
// light a halo that looks like that of a large one, only smaller.
fn halo(uv: vec2f) -> vec3f {
    let fit = -log2(frame.pixel.y * materials[MATERIAL].part.w * 1080.0);
    let start = i32(floor(fit));
    let last = i32(textureNumLevels(early_second)) - 1;
    var sum = vec3f(0.0);
    var within = 0.0;
    var fine = even(uv, clamp(start, 0, last));
    for (var i = 0; i < 6; i++) {
        let coarse = even(uv, clamp(start + i + 1, 0, last));
        let light = mix(fine, coarse, fract(fit));
        fine = coarse;
        let peak = max(max(light.r, light.g), light.b);
        sum += light / sqrt(max(peak, 1e-6));
        if i == 2 {
            within = peak;
        }
    }
    // Within something large it would only wash out the color.
    return sum * materials[MATERIAL].halo * 0.25 * max(1.0 - within, 0.0);
}
fn light_around(uv: vec2f) -> vec3f {
    var light = glow(uv);
    if materials[MATERIAL].halo > 0.0 {
        light += halo(uv);
    }
    return light;
}

// The colors of a table. Their first and last lie in the middle of a texel.
fn looked_up(color: vec3f, size: f32) -> vec3f {
    return textureSampleLevel(lut, linear_clamp, (saturate(color) * (size - 1.0) + 0.5) / size, 0.0).rgb;
}
// As on film most of it lies between dark and bright, and none in black and in white. A place has the same in a part of
// the picture as in all of it.
fn grained(color: vec3f) -> vec3f {
    let m = materials[MATERIAL];
    let cell = vec2i(FRAGCOORD.xy) + vec2i(round(m.part.xy / (m.part.zw * frame.pixel)));
    let noise = scatter2(vec3i(cell, i32(m.tick)));
    let light = saturate(dot(color, vec3f(0.299, 0.587, 0.114)));
    return color + (noise.x + noise.y - 1.0) * m.grain * 0.4 * sqrt(light) * (1.0 - light);
}

fn fragment() {
    let m = materials[MATERIAL];
    let held = textureLoad(scene_color_texture, vec2i(FRAGCOORD.xy), 0);
    var color = held.rgb;
    if SCENE_LIGHT {
        color = bloomed(color, FRAGCOORD);
        color = tone_held(vec4f(color * exp2(m.exposure), held.a), frame.tone);
    }
    if (m.glow > 0.0 || m.halo > 0.0) && !has_bloom() {
        var light: vec3f;
        if EARLY {
            light = early_smooth(FRAGCOORD).rgb;
        } else {
            light = light_around(UV);
        }
        color += light * (1.0 - clamp(color, vec3f(0.0), vec3f(1.0)));
    }
    if !SCENE_LIGHT {
        color *= exp2(m.exposure);
    }
    color = (color - 0.5) * m.contrast + 0.5;
    color = mix(vec3f(dot(color, vec3f(0.299, 0.587, 0.114))), color, m.saturation);
    if any(m.dark.rgb != vec3f(1.0)) || any(m.bright.rgb != vec3f(1.0)) {
        let light = clamp(dot(color, vec3f(0.299, 0.587, 0.114)), 0.0, 1.0);
        color *= 1.0 + (1.0 - light) * (1.0 - light) * (m.dark.rgb - 1.0) + light * light * (m.bright.rgb - 1.0);
    }
    let edge = m.part.xy + UV * m.part.zw - 0.5;
    color *= 1.0 - m.vignette * 2.0 * dot(edge, edge);
    if SCENE_LIGHT {
        // What is see-through is multiplied with its alpha. What only adds light has hardly any, see `tone_held`.
        let shines = saturate(max(max(color.r, color.g), color.b));
        let cover = select(1.0, max(max(held.a, shines), 1e-4), PRESERVE_ALPHA);
        if m.lut_size > 0.0 {
            color = looked_up(color / cover, m.lut_size) * cover;
        }
        if m.grain > 0.0 {
            color = grained(color / cover) * cover;
        }
    }
    COLOR = vec4f(clamp(color, vec3f(0.0), vec3f(1.0)), 1.0);
}

@fragment
fn fs_half(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(light_around(at.xy * 2.0 * frame.pixel), 1.0);
}
