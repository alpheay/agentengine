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

// What the target of the scene holds. In the range of the display that is the color, and like Godot's compatibility
// renderer it adds a sun with shadows after encoding to sRGB.
fn surface_exit(s: SurfaceLight) -> vec4f {
    if SCENE_LIGHT {
        let held = light_to_scene(s.color + s.sun);
        return vec4f(held, scene_alpha(s.alpha, held));
    }
    return vec4f(linear_to_srgb(s.color) + linear_to_srgb(s.sun), s.alpha);
}
// The same color as light, for a shader that goes on with it. The two conversions are approximations and no exact
// inverses, and the pictures were tuned with both.
fn surface_seen(s: SurfaceLight) -> vec3f {
    if SCENE_LIGHT {
        return s.color + s.sun;
    }
    return srgb_to_linear(surface_exit(s).rgb);
}
