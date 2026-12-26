// The way out of every surface shader. `lit()`, `soft_lit()` and `unlit()` say here what they have found out about
// a pixel, and only this file turns that into what the target holds. So a pipeline that wants something else of all
// surfaces, also of those of a game, changes it in this one place with an `override`.
#include "frame.wgsl"

// Colors are linear light, and directions are in view space.
struct SurfaceLight {
    // All the light that goes to the eye, in the fog, but without `sun`.
    color: vec3f,
    // The sun of `lit()`, which the range of the display adds after the encoding. 0 for the others.
    sun: vec3f,
    alpha: f32,
    // What the surface is. The default pictures do not ask for the rest, so the compiler leaves it out.
    albedo: vec3f,
    // With its bumps. `cross(dpdx(VERTEX), dpdy(VERTEX))` is that of the triangle.
    normal: vec3f,
    roughness: f32,
    metallic: f32,
    // How much of the light from everywhere arrives.
    occlusion: f32,
    // The light of the sun, the lamps and from everywhere as a white surface throws it back, what the surface mirrors
    // of it, and what it shines by itself. None of them is in the fog.
    diffuse: vec3f,
    specular: vec3f,
    emission: vec3f,
}

// Not 0 in the pipelines of `passes.rs`, which ask for what is known of a surface and not for its color. They add 2 for
// one that is seen from both sides, 4 for one that lets something through, and 8 for one that only adds light. With 16
// they are those of `probes.rs`.
override SURFACE_PASS: u32 = 0u;

// The value that `frame.shown` names. Its alpha has the bits of `look` in `passes.rs`, or how much is not let through.
fn surface_value(s: SurfaceLight) -> vec4f {
    var value = s.albedo;
    switch frame.shown {
        case 1u: { value = mat3_from4(frame.inv_view) * s.normal; }
        case 2u: { value = vec3f(s.roughness, s.metallic, s.occlusion); }
        case 3u: { value = s.diffuse; }
        case 4u: { value = vec3f(1.0); }
        case 5u: { value = vec3f(FRAGCOORD.z, 1.0, 0.0); }
        default: {}
    }
    if (SURFACE_PASS & 8u) != 0u {
        // It covers what is behind it as far as it outshines that.
        let bright = shown_color(light_to_scene(s.color));
        return vec4f(value, saturate(s.alpha * max(max(bright.r, bright.g), bright.b)));
    }
    if (SURFACE_PASS & 4u) != 0u {
        return vec4f(value, s.alpha);
    }
    let takes_light = any(s.diffuse != vec3f(0.0)) || any(s.specular != vec3f(0.0)) || any(s.emission != s.albedo);
    let is = 1u + select(2u, 0u, takes_light) + (SURFACE_PASS & 2u) * 2u + select(0u, 8u, any(s.emission > vec3f(0.0)));
    return vec4f(value, f32(is));
}

// All that a probe has to know of a surface, in four numbers of 24 bits, which is what a float keeps: its color as roots,
// where it faces in the world, its own light, and how far away it is, below zero for the back of something solid.
fn surface_packed(s: SurfaceLight) -> vec4f {
    let normal = mat3_from4(frame.inv_view) * normalize(s.normal);
    let e = normal.xy / (abs(normal.x) + abs(normal.y) + abs(normal.z));
    let folded = (1.0 - abs(e.yx)) * select(vec2f(-1.0), vec2f(1.0), e >= vec2f(0.0));
    let facing = vec2u(saturate(select(folded, e, normal.z >= 0.0) * 0.5 + 0.5) * 4095.0 + 0.5);
    // Whoever takes no light throws none back.
    let takes_light = any(s.emission != s.albedo);
    let color = vec3u(sqrt(saturate(select(vec3f(0.0), s.albedo, takes_light))) * 255.0 + 0.5);
    let glow = max(s.emission, vec3f(0.0));
    let most = max(max(glow.r, glow.g), max(glow.b, 1e-6));
    let power = clamp(floor(log2(most)) + 27.0, 0.0, 62.0);
    let light = vec3u(min(glow * exp2(32.0 - power), vec3f(63.0)));
    let is_back = !FRONT_FACING && (SURFACE_PASS & 2u) == 0u;
    return vec4f(f32(color.r | (color.g << 8u) | (color.b << 16u)), f32(facing.x | (facing.y << 12u)),
                 f32(light.r | (light.g << 6u) | (light.b << 12u) | (u32(power) << 18u)),
                 select(-VERTEX.z, VERTEX.z, is_back));
}

// What the target of the scene holds. In the range of the display that is the color, and like Godot's compatibility
// renderer it adds a sun with shadows after encoding to sRGB. Glass that hides more where it shines asks here, and so it
// hides as much of a normal as of the picture.
fn surface_held(s: SurfaceLight) -> vec4f {
    if SCENE_LIGHT {
        let held = light_to_scene(s.color + s.sun);
        return vec4f(held, scene_alpha(s.alpha, held));
    }
    return vec4f(linear_to_srgb(s.color) + linear_to_srgb(s.sun), s.alpha);
}
// The end of `fs`.
fn surface_exit(s: SurfaceLight) -> vec4f {
    if SURFACE_PASS >= 16u {
        return surface_packed(s);
    }
    if SURFACE_PASS != 0u {
        return surface_value(s);
    }
    let held = surface_held(s);
    if AIR != 0u {
        return vec4f(air_grain(held.rgb, FRAGCOORD.xy), held.a);
    }
    return held;
}
// The same color as light, for a shader that goes on with it. The two conversions are approximations and no exact
// inverses, and the pictures were tuned with both.
fn surface_seen(s: SurfaceLight) -> vec3f {
    if SCENE_LIGHT {
        return s.color + s.sun;
    }
    return srgb_to_linear(surface_held(s).rgb);
}
