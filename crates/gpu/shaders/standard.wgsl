//! pass=opaque blend=none cull=back depth=write shadow=shared
// The most used parts of Godot's StandardMaterial3D.
#include "include/spatial.wgsl"
#include "include/lighting.wgsl"

struct Material {
    albedo: vec4f,
    emission: vec4f,
    emission_energy: f32,
    metallic: f32,
    metallic_specular: f32,
    roughness: f32,
    normal_scale: f32,
    vertex_color: u32,
    normal_enabled: u32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var albedo_texture: texture_2d<f32>;
@group(1) @binding(2) var normal_texture: texture_2d<f32>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

fn fragment() {
    var base = materials[MATERIAL].albedo * textureSample(albedo_texture, linear_mipmap_anisotropic_repeat, UV);
    if (materials[MATERIAL].vertex_color != 0u) {
        base *= COLOR;
    }
    ALBEDO = base.rgb;
    METALLIC = materials[MATERIAL].metallic;
    SPECULAR = materials[MATERIAL].metallic_specular;
    ROUGHNESS = materials[MATERIAL].roughness;
    EMISSION = materials[MATERIAL].emission.rgb;
    // The energy counts in light there. The pictures of the display are tuned with one that counts in sRGB.
    if SCENE_LIGHT {
        EMISSION = linear_to_srgb(srgb_to_linear(EMISSION) * materials[MATERIAL].emission_energy);
    } else {
        EMISSION *= materials[MATERIAL].emission_energy;
    }
    NORMAL_MAP = textureSample(normal_texture, linear_mipmap_anisotropic_repeat, UV).rgb;
    NORMAL_MAP_DEPTH = select(0.0, materials[MATERIAL].normal_scale, (materials[MATERIAL].normal_enabled != 0u));
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    @location(2) view_normal: vec3f,
    @location(3) view_tangent: vec3f,
    @location(4) view_binormal: vec3f,
    @location(5) mesh_uv: vec2f,
    @location(6) mesh_color: vec4f,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    var out: Varyings;
    out.clip = clip_position();
    out.draw = DRAW;
    out.view_position = VERTEX;
    out.view_normal = NORMAL;
    out.view_tangent = TANGENT;
    out.view_binormal = BINORMAL;
    out.mesh_uv = UV;
    out.mesh_color = COLOR;
    return out;
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    load_vertex(in);
    place_vertex();
    return shadow_position();
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    NORMAL = in.view_normal;
    TANGENT = in.view_tangent;
    BINORMAL = in.view_binormal;
    UV = in.mesh_uv;
    COLOR = in.mesh_color;
    fragment();
    apply_normal_map();
    return lit();
}
