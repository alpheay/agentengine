// The material of glTF: metal and roughness, with every image that a file can have.
// The shaders `model*.wgsl` differ in what is behind them and in their back sides, and each has a twin
// `soft_model*.wgsl` for the light of `soft.wgsl`. They bring `BLENDED` and `shine()`, the light on the surface.
#include "spatial.wgsl"
#include "lighting.wgsl"

struct Material {
    albedo: vec4f,
    emission: vec4f,
    // Rows of what moves the images on the surface.
    uv_x: vec4f,
    uv_y: vec4f,
    metallic: f32,
    roughness: f32,
    normal_scale: f32,
    occlusion: f32,
    alpha_cut: f32,
    normal_enabled: u32,
    occlusion_uv2: u32,
    double_sided: u32,
    unlit: u32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var albedo_texture: texture_2d<f32>;
@group(1) @binding(2) var normal_texture: texture_2d<f32>;
@group(1) @binding(3) var metal_texture: texture_2d<f32>;
@group(1) @binding(4) var occlusion_texture: texture_2d<f32>;
@group(1) @binding(5) var emission_texture: texture_2d<f32>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

fn placed(uv: vec2f) -> vec2f {
    let at = vec3f(uv, 1.0);
    return vec2f(dot(materials[MATERIAL].uv_x.xyz, at), dot(materials[MATERIAL].uv_y.xyz, at));
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    @location(2) view_normal: vec3f,
    @location(3) view_tangent: vec3f,
    @location(4) view_binormal: vec3f,
    @location(5) mesh_uv: vec4f,
    @location(6) mesh_color: vec4f,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    return Varyings(
        clip_position(), DRAW, VERTEX, NORMAL, TANGENT, BINORMAL, vec4f(placed(UV), placed(UV2)), COLOR);
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    load_vertex(in);
    place_vertex();
    return shadow_position();
}

struct Holes {
    @builtin(position) clip: vec4f,
    @location(0) mesh_uv: vec2f,
    @location(1) alpha: f32,
}

// A shadow with the holes of the surface.
@vertex
fn vs_cut(in: VertexIn) -> Holes {
    load_vertex(in);
    place_vertex();
    return Holes(shadow_position(), placed(UV), COLOR.a);
}

@fragment
fn fs_cut(in: Holes) {
    let image = textureSample(albedo_texture, linear_mipmap_anisotropic_repeat, in.mesh_uv).a;
    if materials[MATERIAL].albedo.a * in.alpha * image < materials[MATERIAL].alpha_cut {
        discard;
    }
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let uv = in.mesh_uv.xy;
    let base = materials[MATERIAL].albedo * in.mesh_color
        * textureSample(albedo_texture, linear_mipmap_anisotropic_repeat, uv);
    let bump = textureSample(normal_texture, linear_mipmap_anisotropic_repeat, uv).rgb;
    let metal = textureSample(metal_texture, linear_mipmap_anisotropic_repeat, uv);
    let shade_uv = select(uv, in.mesh_uv.zw, materials[MATERIAL].occlusion_uv2 != 0u);
    let shade = textureSample(occlusion_texture, linear_mipmap_anisotropic_repeat, shade_uv).r;
    let glow = textureSample(emission_texture, linear_mipmap_anisotropic_repeat, uv).rgb;
    if base.a < materials[MATERIAL].alpha_cut || (!front && materials[MATERIAL].double_sided == 0u) {
        discard;
    }
    load_fragment(in.draw, in.clip, in.view_position, front);
    ALBEDO = base.rgb;
    ALPHA = select(1.0, base.a, BLENDED);
    if materials[MATERIAL].unlit != 0u {
        return unlit();
    }
    NORMAL = in.view_normal;
    if materials[MATERIAL].normal_enabled != 0u {
        TANGENT = in.view_tangent;
        BINORMAL = in.view_binormal;
        // The scale is for the slope alone, as glTF says.
        let slope = (bump.xy * 2.0 - 1.0) * materials[MATERIAL].normal_scale;
        NORMAL = normalize(TANGENT * slope.x + BINORMAL * slope.y + NORMAL * max(bump.z * 2.0 - 1.0, 0.001));
    }
    NORMAL = select(-NORMAL, NORMAL, front);
    METALLIC = materials[MATERIAL].metallic * metal.b;
    ROUGHNESS = clamp(materials[MATERIAL].roughness * metal.g, 0.045, 1.0);
    AO = 1.0 + materials[MATERIAL].occlusion * (shade - 1.0);
    EMISSION = materials[MATERIAL].emission.rgb * glow;
    return shine();
}
