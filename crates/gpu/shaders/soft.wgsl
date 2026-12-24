//! pass=opaque blend=none cull=back depth=write shadow=shared
// Any solid surface. All but the pictures belongs to the copy, so that a thousand different boxes are one draw:
// its custom numbers are metal, roughness and the red and green of its own light. The blue is where a solid
// color has no use for the alpha.
#include "include/spatial.wgsl"
#include "include/soft.wgsl"

struct Material {
    // The plain color, whatever the light.
    unshaded: u32,
    normal_scale: f32,
    // A figure is alone in its mesh, and each part of it has a color, metal, roughness and light here.
    alone: u32,
    tint: vec4f,
    surface: vec4f,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var albedo_texture: texture_2d<f32>;
@group(1) @binding(2) var normal_texture: texture_2d<f32>;
// Roughness in its green and metal in its blue, for a figure.
@group(1) @binding(3) var metal_texture: texture_2d<f32>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    @location(2) view_normal: vec3f,
    @location(3) view_tangent: vec3f,
    @location(4) view_binormal: vec3f,
    @location(5) mesh_uv: vec2f,
    @location(6) mesh_color: vec4f,
    @location(7) @interpolate(flat) custom: vec4f,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    return Varyings(clip_position(), DRAW, VERTEX, NORMAL, TANGENT, BINORMAL, UV, COLOR, INSTANCE_CUSTOM);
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
    let m = materials[MATERIAL];
    let texel = textureSample(albedo_texture, linear_mipmap_anisotropic_repeat, in.mesh_uv);
    NORMAL = in.view_normal;
    TANGENT = in.view_tangent;
    BINORMAL = in.view_binormal;
    NORMAL_MAP = textureSample(normal_texture, linear_mipmap_anisotropic_repeat, in.mesh_uv).rgb;
    ALBEDO = texel.rgb * in.mesh_color.rgb;
    METALLIC = in.custom.x;
    ROUGHNESS = in.custom.y;
    var light = vec3f(in.custom.zw, in.mesh_color.a);
    if m.alone != 0u {
        let worn = textureSample(metal_texture, linear_mipmap_anisotropic_repeat, in.mesh_uv);
        ALBEDO *= m.tint.rgb;
        METALLIC = m.surface.x * worn.b;
        ROUGHNESS = m.surface.y * worn.g;
        light = vec3f(m.surface.zw, m.tint.a);
    }
    if m.unshaded != 0u {
        return unlit();
    }
    if m.normal_scale > 0.0 {
        NORMAL_MAP_DEPTH = m.normal_scale;
        apply_normal_map();
    }
    return soft_lit(light);
}
