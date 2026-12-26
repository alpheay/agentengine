// The curves that make a color for the display from the light of a scene: `Tone` in agentengine-render, in its order.
#include "range.wgsl"

// AgX, from "Minimal AgX Implementation" by Benjamin Wrensch (MIT, see THIRD-PARTY.md) after Troy Sobotka. It takes 16.5
// stops around grey. Bright light loses its color evenly, as on film, and white under a light of 1 is no more than 79 %.
fn tone_agx(light: vec3f) -> vec3f {
    const INTO = mat3x3f(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104);
    const BACK = mat3x3f(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
    const LEAST = -12.47393;
    const MOST = 4.026069;
    let x = (clamp(log2(max(INTO * light, vec3f(1e-10))), vec3f(LEAST), vec3f(MOST)) - LEAST) / (MOST - LEAST);
    let x2 = x * x;
    let x4 = x2 * x2;
    let y = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
    // It is encoded already.
    return saturate(BACK * y);
}

// After the Khronos PBR Neutral Tone Mapper (Apache 2.0, see THIRD-PARTY.md): all colors below 0.8 stay what they are,
// and what is brighter bends towards 1 and slowly loses its color. Changed: the original first takes away the 4 % that
// smooth things mirror of a white room. Here a rough one mirrors hardly any of it and a plain color nothing, so that
// step would darken them, and turn a night black.
fn tone_neutral(light: vec3f) -> vec3f {
    const START = 0.8;
    const REST = 1.0 - START;
    let peak = max(max(light.r, light.g), light.b);
    if peak <= START {
        return linear_to_srgb(light);
    }
    let bent = 1.0 - REST * REST / (peak + REST - START);
    let pale = 1.0 - 1.0 / (0.15 * (peak - bent) + 1.0);
    return linear_to_srgb(mix(light * (bent / peak), vec3f(bent), pale));
}

// No curve for the eye, but ACEScct (S-2016-001 of the Academy): the logarithm of the light in the colors of ACES, from 0
// to a light of 222. A table of colors that brings its own curve starts from there.
fn tone_log(light: vec3f) -> vec3f {
    const INTO = mat3x3f(
        0.6130974024, 0.0701937225, 0.0206155929,
        0.3395231462, 0.9163538791, 0.1095697729,
        0.0473794514, 0.0134523985, 0.8698146342);
    let wide = INTO * light;
    let line = 10.5402377416545 * wide + 0.0729055341958355;
    return saturate(select((log2(max(wide, vec3f(0.0078125))) + 9.72) / 17.52, line, wide <= vec3f(0.0078125)));
}

// From light, already with its exposure, to sRGB from 0 to 1.
fn tone_curve(light: vec3f, tone: u32) -> vec3f {
    let sound = clamp(light, vec3f(0.0), vec3f(MOST_LIGHT));
    if tone == 0u {
        return tone_agx(sound);
    }
    if tone == 2u {
        return tone_log(sound);
    }
    return tone_neutral(sound);
}
// The same for what a target holds. With a clear background its light is multiplied with its alpha, and the curve is for
// the light alone. What only adds light has hardly any alpha, so that counts as if it covered as much as it shines.
fn tone_held(held: vec4f, tone: u32) -> vec3f {
    let clear = saturate(1.0 - held.a);
    let shines = saturate(max(max(held.r, held.g), held.b));
    let cover = max(max(held.a, shines * pow(clear, 8.0)), 1e-4);
    return tone_curve(held.rgb / cover, tone) * cover;
}
