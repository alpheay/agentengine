// What the pictures of a scene hold until `grade.wgsl` has made a color of it.
//
// In the range of the display, the default, that is sRGB from 0 to 1: every surface encodes its light, and things blend
// in it. In the range of the scene it is linear light times the exposure, and nothing ends at 1. A shader need not know
// which of the two it is. It says what it has as light, with the functions here and in `frame.wgsl`:
//   light_to_scene(light)      what the target holds for this light
//   scene_to_light(held)       and back
//   scene_alpha(alpha, held)   how much of it covers, for something that blends
//   shown_color(held)          how bright that looks, from 0 to 1
//   glare_color(held)          the same for the glow of the lens
#include "std.wgsl"

override SCENE_LIGHT: bool = false;

// Far more than white is for any curve. What an accident makes endless ends here, before a blur spreads it.
const MOST_LIGHT: f32 = 8192.0;

// Straight up to 0.7, then slower and slower towards 1.
fn soft_end(color: vec3f) -> vec3f {
    let over = max(color - 0.7, vec3f(0.0));
    return min(color, vec3f(0.7)) + over / (1.0 + over / 0.3);
}

// How bright something looks that a target holds, as sRGB: what the display would get without a curve of a thing in the
// light. Glass asks, which hides more where it shines.
fn shown_color(held: vec3f) -> vec3f {
    if SCENE_LIGHT {
        return linear_to_srgb(soft_end(max(held, vec3f(0.0))));
    }
    return held;
}

// The same for whoever asks what glows. In the range of the display only paint in the light has the soft end, and what
// shines by itself is white from 1 on. A target of light holds the sum of both. So up to 1.2, about white paint in the
// sun, this is paint, and from 2 on it is a lamp.
fn glare_color(held: vec3f) -> vec3f {
    if SCENE_LIGHT {
        let light = max(held, vec3f(0.0));
        let lamp = smoothstep(1.2, 2.0, max(max(light.r, light.g), light.b));
        return linear_to_srgb(mix(soft_end(light), min(light, vec3f(1.0)), lamp));
    }
    return held;
}

// Half a veil in sRGB is another half in light: a white one would be too bright there and a dark one hardly seen. So
// what is dark hides as much as in sRGB on a bright ground. For something bright no single number is right on every
// ground, and this one lies between the ones for black and for grey. It may be above 1 for light that is only added.
fn scene_alpha(alpha: f32, held: vec3f) -> f32 {
    if SCENE_LIGHT {
        let a = max(alpha, 0.0);
        let dark = 1.0 - srgb_to_linear(vec3f(saturate(1.0 - a))).x;
        return mix(dark, a * sqrt(a), sqrt(saturate(max(max(held.r, held.g), held.b))));
    }
    return alpha;
}
