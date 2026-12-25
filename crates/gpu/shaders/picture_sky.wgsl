//! pass=sky
// A picture of everything around, twice as wide as high, whose middle is the north. It can turn into a second one.
#include "include/sky.wgsl"

struct Material {
    // The haze at the horizon and below it, and what it gains towards +X and +Z.
    horizon: vec3f,
    // How much of the picture it covers there.
    haze: f32,
    east: vec3f,
    south: vec3f,
    // To the right, in whole turns.
    turn: f32,
    strength: f32,
    // How much of the second picture is seen.
    blend: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var next_picture: texture_2d<f32>;

// The level follows from the angle that a pixel covers and not from how the numbers change between pixels: they jump
// where the ends of the picture meet, and near the poles everything would be a blur.
fn look(image: texture_2d<f32>, at: vec2f, angle: f32) -> vec3f {
    let height = f32(textureDimensions(image).y);
    let level = clamp(log2(max(angle * height / PI, 1.0)), 0.0, f32(textureNumLevels(image) - 1u));
    // The picture repeats around, but not from above to below.
    let edge = 0.5 * exp2(ceil(level)) / height;
    let place = vec2f(at.x, clamp(at.y, min(edge, 0.5), max(1.0 - edge, 0.5)));
    return srgb_to_linear(textureSampleLevel(image, linear_mipmap_repeat, place, level).rgb);
}

fn sky() {
    let m = materials[MATERIAL];
    let angle = max(length(dpdx(EYEDIR)), length(dpdy(EYEDIR)));
    let at = vec2f(atan2(EYEDIR.x, -EYEDIR.z) / TAU + 0.5 - m.turn, acos(clamp(EYEDIR.y, -1.0, 1.0)) / PI);
    var light = vec3f(0.0);
    if m.blend < 1.0 {
        light = look(picture, at, angle);
    }
    if m.blend > 0.0 {
        light = mix(light, look(next_picture, at, angle), m.blend);
    }
    light *= m.strength;
    // The ground ends somewhere, and what lies behind it is haze. It is thickest where the eye looks furthest.
    let around = normalize(vec3f(EYEDIR.x, 1e-6, EYEDIR.z));
    let haze = max(m.horizon + m.east * around.x + m.south * around.z, vec3f(0.0));
    // Further down there is ground, darker than any sky. One sees it from a high place, and metal mirrors it.
    let below = haze * (1.0 - 0.65 * smoothstep(0.08, 0.55, -EYEDIR.y));
    light = mix(light, below, m.haze * (1.0 - smoothstep(0.0, 0.09, EYEDIR.y)));
    COLOR = linear_to_srgb(light);
}
