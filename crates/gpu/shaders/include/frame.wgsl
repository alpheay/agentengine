// What all draws of one pass share: group 0.
#include "std.wgsl"
#include "range.wgsl"
#include "tone.wgsl"

// What `air.wgsl` in this folder needs. All 0 in a picture without air.
struct AirNumbers {
    // Scale and shape of the slices, how far the grid reaches in metres, and how far one sees at all.
    depth: vec4f,
    // The light that has shadows, as all lights with the factor of `sun_color`.
    sun: vec3f,
    // What a metre at the ground takes away of the light, and all that follows below.
    density: f32,
    sun_way: vec3f,
    scatter: f32,
    color: vec3f,
    // One over the height in which it gets thin.
    thinner: f32,
    // The background of a view without a sky, in sRGB.
    behind: vec3f,
    // Of the camera above the ground of the air.
    height: f32,
}

struct Frame {
    // View space looks along -z. The shaders' own projection has z from 1 at the
    // near plane to -1 at the far plane and y pointing down the screen.
    view: mat4x4f,
    inv_view: mat4x4f,
    projection: mat4x4f,
    inv_projection: mat4x4f,
    // View space to clip space of the GPU.
    clip: mat4x4f,
    // View space to a place in the shadow atlas.
    shadow_near: mat4x4f,
    shadow_far: mat4x4f,
    camera: vec3f,
    time: f32,
    viewport: vec2f,
    pixel: vec2f,
    ambient: vec3f,
    reflection: f32,
    fog_color: vec3f,
    fog_density: f32,
    fog_begin: f32,
    fog_end: f32,
    fog_curve: f32,
    sun_scatter: f32,
    // The sun casts shadows, the fill light does not. Both directions are in
    // view space and point to the light.
    sun: vec3f,
    sun_specular: f32,
    sun_color: vec3f,
    shadow_opacity: f32,
    fill: vec3f,
    fill_specular: f32,
    fill_color: vec3f,
    fog: f32,
    shadow_split: vec2f,
    shadow_fade: vec2f,
    shadow_normal_bias: vec2f,
    shadow_pixel: f32,
    shadow_bias: f32,
    spot_clip: mat4x4f,
    // Where the zero of all positions is in the world, on whole multiples of 1024 m.
    origin: vec3f,
    // With `SURFACE_PASS`: which value of a surface is wanted.
    shown: u32,
    // Columns, rows and slices of the grid of lamps, all 0 without one. `lamp_cell`
    // reads this and the next.
    lamp_grid: vec4u,
    // Scale and shift of the slices, the depth behind which there are no lamps, and one over
    // the width of the atlas in `spot_depth`.
    lamp_depth: vec4f,
    // With `SKY_SIDES`: what the fog gains towards +X and +Z of the world, and what the ambient light gains for a
    // surface that faces an axis of the world.
    fog_east: vec4f,
    fog_south: vec4f,
    ambient_along: mat3x4f,
    // In the range of the scene: what light is multiplied with, and the number of the curve in `tone.wgsl`.
    exposure: f32,
    tone: u32,
    // Which maps of `smoke.wgsl` this picture has: 1 for the sun, 2 for the spotlight with its own map.
    smoke: u32,
    // How much of the light leaves its place, see `bloom.wgsl`.
    bloom: vec3f,
    air: AirNumbers,
}

struct Light {
    position: vec3f,
    inv_radius: f32,
    color: vec3f,
    attenuation: f32,
    direction: vec3f,
    specular: f32,
    // Below -1 for a light that shines everywhere.
    cone: f32,
    cone_attenuation: f32,
    // Of the one spotlight whose map `frame.spot_clip` belongs to.
    casts_shadow: f32,
    layers: u32,
}

// The shadow of one lamp in the atlas.
struct LampMap {
    // Rows of the transform from the space of the camera to that of the lamp.
    to_lamp: array<vec4f, 3>,
    // The corners of the six faces in steps of 64 texels, 8 bits per number.
    tiles: vec3u,
    // 0 without a shadow, 1 for a cone and 6 for a lamp that shines everywhere.
    faces: u32,
    // Texels of one face, and one over half its width at distance 1.
    size: f32,
    spread: f32,
    // depth = x + y / distance
    depth: vec2f,
    // Of the filter, in texels.
    radius: f32,
    bias: f32,
    opacity: f32,
    // The faces with smoke, one bit each, and from bit 8 on how strong its shadow is, up to 255.
    smoke: u32,
}

struct Draw {
    // Rows of the node's own transform.
    model: array<vec4f, 3>,
    // One bit per light that reaches the object.
    lights: u32,
    first_instance: u32,
    // Bit 0 requests motion. Bits 1 and 2 exclude the sun and fill light. Bit 3 marks
    // copies with plain normals.
    mode: u32,
    layers: u32,
}

struct Instance {
    // Instance transform relative to the floating origin.
    model: array<vec4f, 3>,
    color: vec2u,
    custom: vec2u,
    draw: u32,
    pad: array<u32, 3>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> lights: array<Light>;
@group(0) @binding(2) var<storage, read> draws: array<Draw>;
@group(0) @binding(3) var<storage, read> instances: array<Instance>;

@group(0) @binding(4) var nearest_clamp: sampler;
@group(0) @binding(5) var nearest_repeat: sampler;
@group(0) @binding(6) var linear_clamp: sampler;
@group(0) @binding(7) var linear_repeat: sampler;
@group(0) @binding(8) var nearest_mipmap_clamp: sampler;
@group(0) @binding(9) var nearest_mipmap_repeat: sampler;
@group(0) @binding(10) var linear_mipmap_clamp: sampler;
@group(0) @binding(11) var linear_mipmap_repeat: sampler;
@group(0) @binding(12) var linear_mipmap_anisotropic_clamp: sampler;
@group(0) @binding(13) var linear_mipmap_anisotropic_repeat: sampler;
// One for each of `lights`. Only read with a grid.
@group(0) @binding(14) var<storage, read> lamp_maps: array<LampMap>;
// Where the list of each cell starts, and then the lists.
@group(0) @binding(15) var<storage, read> lamp_cells: array<u32>;

// Only the color passes bind these.
@group(2) @binding(0) var shadow_atlas: texture_depth_2d;
@group(2) @binding(1) var shadow_compare: sampler_comparison;
@group(2) @binding(2) var radiance: texture_cube<f32>;
// The map of the one spotlight that has its own, or else the atlas of all lamps.
@group(2) @binding(3) var spot_depth: texture_depth_2d;
@group(3) @binding(0) var scene_color_texture: texture_2d<f32>;
@group(3) @binding(1) var scene_depth_texture: texture_2d<f32>;

// What a target of the scene holds for light, and the light behind that, see `range.wgsl`.
fn light_to_scene(light: vec3f) -> vec3f {
    if SCENE_LIGHT {
        return clamp(light * frame.exposure, vec3f(0.0), vec3f(MOST_LIGHT));
    }
    return linear_to_srgb(light);
}
fn scene_to_light(held: vec3f) -> vec3f {
    if SCENE_LIGHT {
        return held / frame.exposure;
    }
    return srgb_to_linear(held);
}

// For the last step of a picture, which gets colors and no light.
override AFTER_CURVE: bool = false;

// The solid scene behind a transparent surface, one texel of its only level.
// Godot's OpenGL renderer makes such a copy, so a reflection in rough
// water is broken up by the waves and never blurred.
//
// It is sRGB in both ranges, so `srgb_to_linear` gives its light. In the range of the scene that goes on above 1.
fn scene_color(uv: vec2f) -> vec4f {
    let held = textureSampleLevel(scene_color_texture, nearest_clamp, uv, 0.0);
    if SCENE_LIGHT {
        if AFTER_CURVE {
            return vec4f(tone_held(held, frame.tone), held.a);
        }
        return vec4f(linear_to_srgb(scene_to_light(held.rgb)), held.a);
    }
    return held;
}
// The same as light.
fn scene_light(uv: vec2f) -> vec3f {
    return scene_to_light(textureSampleLevel(scene_color_texture, nearest_clamp, uv, 0.0).rgb);
}
fn scene_depth(uv: vec2f) -> vec4f {
    let at = clamp(vec2i(floor(uv * frame.viewport)), vec2i(0), vec2i(frame.viewport) - 1);
    return vec4f(textureLoad(scene_depth_texture, at, 0).r, 0.0, 0.0, 1.0);
}

// Fog and ambient light differ between the sides of the sky, as in the picture of one.
override SKY_SIDES: bool = false;

// The color of the fog in the direction of a point in view space, where it differs around the horizon.
fn fog_side(point: vec3f) -> vec3f {
    let to = normalize(mat3_from4(frame.inv_view) * point);
    return max(frame.fog_color + frame.fog_east.rgb * to.x + frame.fog_south.rgb * to.z, vec3f(0.0));
}

// The cell of the grid of lamps that a point in view space lies in: where its lamps start and end in
// `lamp_cells`, counted in half words. A fragment shader can read it, a vertex shader cannot.
fn lamp_cell(point: vec3f) -> vec2u {
    let depth = -point.z;
    if depth > frame.lamp_depth.z {
        return vec2u(0u);
    }
    let grid = frame.lamp_grid.xyz;
    let w = frame.clip[2].w * point.z + frame.clip[3].w;
    let at = vec2f(frame.clip[0].x, frame.clip[1].y) * point.xy + frame.clip[2].xy * point.z + frame.clip[3].xy;
    let picture = at * vec2f(1.0, -1.0) / w * 0.5 + 0.5;
    let slice = log2(max(depth, 1e-6)) * frame.lamp_depth.x + frame.lamp_depth.y;
    let cell = vec3u(clamp(vec3f(picture * vec2f(grid.xy), slice), vec3f(0.0), vec3f(grid) - 1.0));
    let index = (cell.z * grid.y + cell.y) * grid.x + cell.x;
    return vec2u(lamp_cells[index], lamp_cells[index + 1u]);
}

// Which face of a cube a direction points to, and the direction as this face sees it: right, up
// and the distance along its axis. `turn` in maps.rs of the renderer does the same.
fn lamp_side(v: vec3f) -> u32 {
    let size = abs(v);
    if size.z >= size.x && size.z >= size.y {
        return select(1u, 0u, v.z < 0.0);
    }
    if size.x >= size.y {
        return select(3u, 2u, v.x < 0.0);
    }
    return select(5u, 4u, v.y < 0.0);
}
fn lamp_face(face: u32, v: vec3f) -> vec3f {
    switch face {
        case 0u: { return vec3f(v.x, v.y, -v.z); }
        case 1u: { return vec3f(-v.x, v.y, v.z); }
        case 2u: { return vec3f(-v.z, v.y, -v.x); }
        case 3u: { return vec3f(v.z, v.y, v.x); }
        case 4u: { return vec3f(v.x, -v.z, -v.y); }
        default: { return vec3f(v.x, v.z, v.y); }
    }
}
