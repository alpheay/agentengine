//! pass=opaque blend=none cull=back depth=write shadow=own
// Trees, bushes and stones: many copies of a few shapes that move in the wind. The alpha of a corner says how much it
// feels of it. A copy has its shade in its color, and in its custom numbers its own chance and its size.
#include "include/spatial.wgsl"
#include "include/soft.wgsl"
#include "include/land.wgsl"

struct Material {
    // In the world, and where a copy has vanished. 0 is never.
    eye: vec3f,
    distance: f32,
    // See `blown`.
    wind: vec4f,
    tint: vec4f,
    // Of snow or sand on top. The alpha is how much of it there is.
    cover: vec4f,
    roughness: f32,
    metallic: f32,
    // For a model from a file: it bends more the higher a corner is, by this for one metre. Below 0 the corners tell it.
    bend: f32,
    // How much light comes through leaves.
    through: f32,
    faceted: u32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var albedo_texture: texture_2d<f32>;
// Nothing here stands on heights of its own, but `land.wgsl` has functions that do.
@group(1) @binding(2) var heights: texture_2d<f32>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    @location(2) view_normal: vec3f,
    @location(3) mesh_uv: vec2f,
    // The alpha is how much it is a leaf.
    @location(4) mesh_color: vec4f,
}

fn place_plant(in: VertexIn) {
    load_vertex(in);
    let m = materials[MATERIAL];
    let root = MODEL_MATRIX[3].xyz + frame.origin;
    var shown = 1.0;
    if m.distance > 0.0 {
        shown = 1.0 - smoothstep(m.distance * 0.85, m.distance, distance(root, m.eye));
    }
    let high = max(VERTEX.y, 0.0) * INSTANCE_CUSTOM.y;
    let soft = select(in.color.a * (0.35 + 0.12 * high), high * high * m.bend, m.bend >= 0.0);
    VERTEX *= shown;
    place_vertex();
    if soft > 0.0 {
        let push = blown(root.xz, vec4f(m.wind.xyz, frame.time), INSTANCE_CUSTOM.x) * soft * shown;
        // Leaves tremble on their own.
        let leaf = sin(frame.time * 4.1 + dot(in.position, vec3f(3.1, 2.3, 4.7))) * length(m.wind.xy) * 0.05 * soft;
        VERTEX += mat3_from4(frame.view) * vec3f(push.x, leaf - 0.12 * dot(push, push), push.y);
    }
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    place_plant(in);
    return Varyings(clip_position(), DRAW, VERTEX, NORMAL, UV, vec4f(COLOR.rgb, in.color.a));
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    place_plant(in);
    return shadow_position();
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let m = materials[MATERIAL];
    NORMAL = normalize(in.view_normal);
    if m.faceted != 0u {
        NORMAL = normalize(cross(dpdy(in.view_position), dpdx(in.view_position)));
    }
    let texel = textureSample(albedo_texture, linear_mipmap_anisotropic_repeat, in.mesh_uv);
    ALBEDO = in.mesh_color.rgb * m.tint.rgb * texel.rgb;
    if SCENE_LIGHT { ALBEDO = sound_color(ALBEDO); }
    let up = dot(NORMAL, frame.view[1].xyz);
    let edge = 1.0 - m.cover.a;
    ALBEDO = mix(ALBEDO, m.cover.rgb, smoothstep(edge - 0.12, edge + 0.12, up) * step(0.001, m.cover.a));
    ROUGHNESS = m.roughness;
    METALLIC = m.metallic;
    SPECULAR = 0.3;
    // The few corners of a crown would draw the edge of its own shadow as a line, so leaves ask a step outside of it.
    VERTEX += NORMAL * 0.35 * smoothstep(0.1, 0.6, in.mesh_color.a) * m.through;
    BACKLIGHT = srgb_to_linear(ALBEDO) * m.through * smoothstep(0.1, 0.6, in.mesh_color.a);
    return soft_lit(vec3f(0.0));
}
