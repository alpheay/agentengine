//! pass=opaque blend=none cull=back depth=write shadow=own
// The ground. All pieces of a terrain share one flat grid of 32 cells, and the heights come from a texture. The
// further away, the fewer corners count, and each goes over slowly into the next coarser land.
#include "include/spatial.wgsl"
#include "include/soft.wgsl"
#include "include/land.wgsl"

struct Material {
    // In metres, and how many cells that is.
    size: vec2f,
    cells: vec2f,
    // In the space of the terrain.
    eye: vec3f,
    // How deep its sides go down.
    foot: f32,
    detail: vec2f,
    // The slopes between which cliff begins, as the height of the normal.
    steep: vec2f,
    // Above and below these heights there is `peak` and `shore`.
    zones: vec2f,
    // How strong the patterns are.
    grain: f32,
    faceted: u32,
    // Of ground, path, shore, cliff and peak. The alpha is the roughness.
    colors: array<vec4f, 5>,
    // The alpha is one over the size of the pattern in metres.
    seconds: array<vec4f, 5>,
    // Which of them have a picture of their own: one bit each.
    pictured: u32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var heights: texture_2d<f32>;
// The normal, and how much of the sky is seen.
@group(1) @binding(2) var normals: texture_2d<f32>;
// Of path, shore, cliff and peak.
@group(1) @binding(3) var paint: texture_2d<f32>;
// Color, and in the alpha what stands out of the ground first where two meet.
@group(1) @binding(4) var ground_texture: texture_2d<f32>;
@group(1) @binding(5) var path_texture: texture_2d<f32>;
@group(1) @binding(6) var shore_texture: texture_2d<f32>;
@group(1) @binding(7) var cliff_texture: texture_2d<f32>;
@group(1) @binding(8) var peak_texture: texture_2d<f32>;
@group(1) @binding(9) var ground_bumps: texture_2d<f32>;
@group(1) @binding(10) var path_bumps: texture_2d<f32>;
@group(1) @binding(11) var shore_bumps: texture_2d<f32>;
@group(1) @binding(12) var cliff_bumps: texture_2d<f32>;
@group(1) @binding(13) var peak_bumps: texture_2d<f32>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) view_position: vec3f,
    // In metres from the middle of the terrain.
    @location(2) local: vec3f,
    // Below the edge of a piece, or of the whole land.
    @location(3) under: f32,
}

// The mesh has cells along x and z, and 1 for y where a side goes down from the edge.
fn place_ground(in: VertexIn) {
    load_vertex(in);
    let m = materials[MATERIAL];
    let at = VERTEX.xz + INSTANCE_CUSTOM.xy * 32.0;
    let cell = m.size / m.cells;
    let flat_place = at * cell - m.size * 0.5;
    let fine = textureLoad(heights, vec2i(at), 0).r;
    let pixel = pixel_at(vec3f(flat_place.x, fine, flat_place.y), m.eye, m.detail);
    var height = drawn_height(at, ground_level(pixel, max(cell.x, cell.y)));
    UV2 = vec2f(0.0);
    if VERTEX.y > 0.5 {
        // Between two pieces it only has to hide a gap that is thinner than a pixel.
        let border = any(at <= vec2f(0.0)) || any(at >= m.cells);
        UV2.y = select(0.0, height - m.foot, border);
        height = select(height - 3.0 * pixel, m.foot, border);
    }
    VERTEX = vec3f(flat_place.x, height, flat_place.y);
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    place_ground(in);
    let local = VERTEX;
    place_vertex();
    return Varyings(clip_position(), DRAW, VERTEX, local, UV2.y);
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    place_ground(in);
    place_vertex();
    return shadow_position();
}

// The patterns, sharp also where the ground is seen from the side.
fn color_of(which: u32, at: vec2f, dx: vec2f, dy: vec2f) -> vec4f {
    switch which {
        case 0u: { return textureSampleGrad(ground_texture, linear_mipmap_anisotropic_repeat, at, dx, dy); }
        case 1u: { return textureSampleGrad(path_texture, linear_mipmap_anisotropic_repeat, at, dx, dy); }
        case 2u: { return textureSampleGrad(shore_texture, linear_mipmap_anisotropic_repeat, at, dx, dy); }
        case 3u: { return textureSampleGrad(cliff_texture, linear_mipmap_anisotropic_repeat, at, dx, dy); }
        default: { return textureSampleGrad(peak_texture, linear_mipmap_anisotropic_repeat, at, dx, dy); }
    }
}
// The same quickly. `wide` is how much of the pattern a pixel covers.
fn blurred_color_of(which: u32, at: vec2f, wide: f32) -> vec4f {
    switch which {
        case 0u: { return textureSampleLevel(ground_texture, linear_mipmap_repeat, at, blur_of(ground_texture, wide)); }
        case 1u: { return textureSampleLevel(path_texture, linear_mipmap_repeat, at, blur_of(path_texture, wide)); }
        case 2u: { return textureSampleLevel(shore_texture, linear_mipmap_repeat, at, blur_of(shore_texture, wide)); }
        case 3u: { return textureSampleLevel(cliff_texture, linear_mipmap_repeat, at, blur_of(cliff_texture, wide)); }
        default: { return textureSampleLevel(peak_texture, linear_mipmap_repeat, at, blur_of(peak_texture, wide)); }
    }
}
fn bump_of(which: u32, at: vec2f, wide: f32) -> vec2f {
    var texel: vec4f;
    switch which {
        case 0u: { texel = textureSampleLevel(ground_bumps, linear_mipmap_repeat, at, blur_of(ground_bumps, wide)); }
        case 1u: { texel = textureSampleLevel(path_bumps, linear_mipmap_repeat, at, blur_of(path_bumps, wide)); }
        case 2u: { texel = textureSampleLevel(shore_bumps, linear_mipmap_repeat, at, blur_of(shore_bumps, wide)); }
        case 3u: { texel = textureSampleLevel(cliff_bumps, linear_mipmap_repeat, at, blur_of(cliff_bumps, wide)); }
        default: { texel = textureSampleLevel(peak_bumps, linear_mipmap_repeat, at, blur_of(peak_bumps, wide)); }
    }
    // Up in a picture is the other way than its second coordinate.
    return (texel.xy * 2.0 - 1.0) * vec2f(1.0, -1.0);
}
fn blur_of(pattern: texture_2d<f32>, wide: f32) -> f32 {
    return log2(max(wide * f32(textureDimensions(pattern).x), 1.0));
}

struct Look {
    color: vec3f,
    // What stands out first where two materials meet.
    height: f32,
    // To add to the normal.
    bump: vec3f,
    roughness: f32,
}
struct Place {
    local: vec3f,
    dx: vec3f,
    dy: vec3f,
    normal: vec3f,
    // From one color of a material to the other.
    soft: f32,
}

fn tinted(which: u32, texel: vec4f, soft: f32) -> vec4f {
    let m = materials[MATERIAL];
    let color = mix(m.colors[which].rgb, m.seconds[which].rgb, soft);
    if (m.pictured >> which & 1u) != 0u {
        return vec4f(color * texel.rgb, dot(texel.rgb, vec3f(0.3, 0.6, 0.1)));
    }
    // Triangles that show want calm colors.
    return vec4f(color * mix(vec3f(1.0), 2.0 * texel.rgb, m.grain * select(1.0, 0.4, m.faceted != 0u)), texel.a);
}

struct Pattern {
    texel: vec4f,
    bump: vec2f,
}
// A pattern is mixed with itself, larger and turned, so that nobody sees where it repeats. From afar the large one
// counts more, and in the end only its mean is left.
fn pattern(which: u32, at: vec2f, dx: vec2f, dy: vec2f) -> Pattern {
    let wide = max(length(dx), length(dy));
    var bump = vec2f(0.0);
    if wide < 0.12 {
        bump = bump_of(which, at, wide);
    }
    if (materials[MATERIAL].pictured >> which & 1u) != 0u {
        return Pattern(color_of(which, at, dx, dy), bump);
    }
    const TURN = mat2x2f(0.2147, 0.1163, -0.1163, 0.2147);
    let far = smoothstep(0.004, 0.03, wide);
    var texel = blurred_color_of(which, TURN * at, wide * 0.2442);
    if far < 1.0 {
        texel = mix(color_of(which, at, dx, dy), texel, 0.45 + 0.55 * far);
    }
    return Pattern(vec4f(mix(texel.rgb, vec3f(0.5), 0.45 * far), texel.a), bump);
}

// Seen from above.
fn level_look(which: u32, p: Place) -> Look {
    let m = materials[MATERIAL];
    let scale = m.seconds[which].a;
    let found = pattern(which, p.local.xz * scale, p.dx.xz * scale, p.dy.xz * scale);
    let own = tinted(which, found.texel, p.soft);
    return Look(own.rgb, own.a, vec3f(found.bump.x, 0.0, found.bump.y), m.colors[which].a);
}

// The same from three sides, for what is too steep for a pattern from above.
fn steep_look(which: u32, p: Place) -> Look {
    let m = materials[MATERIAL];
    let scale = m.seconds[which].a;
    var share = max(pow(abs(p.normal), vec3f(5.0)) - 0.02, vec3f(0.0));
    share /= share.x + share.y + share.z;
    var texel = vec4f(0.0);
    var bump = vec3f(0.0);
    // A picture stands upright on a wall.
    let up = vec2f(scale, -scale);
    if share.x > 0.0 {
        let own = pattern(which, p.local.zy * up, p.dx.zy * up, p.dy.zy * up);
        texel += share.x * own.texel;
        bump += share.x * vec3f(0.0, -own.bump.y, own.bump.x);
    }
    if share.y > 0.0 {
        let own = pattern(which, p.local.xz * scale, p.dx.xz * scale, p.dy.xz * scale);
        texel += share.y * own.texel;
        bump += share.y * vec3f(own.bump.x, 0.0, own.bump.y);
    }
    if share.z > 0.0 {
        let own = pattern(which, p.local.xy * up, p.dx.xy * up, p.dy.xy * up);
        texel += share.z * own.texel;
        bump += share.z * vec3f(own.bump.x, -own.bump.y, 0.0);
    }
    // Rock lies in layers.
    let bands = spots(vec2f(p.local.y * 0.24 + p.soft * 0.8, 3.7));
    let own = tinted(which, texel, smoothstep(0.3, 0.7, bands * 0.75 + p.soft * 0.25));
    return Look(own.rgb, own.a, bump, m.colors[which].a);
}

// One material over what lies there already. Stones look out of the grass before the grass is gone.
fn covered(below: Look, above: Look, share: f32) -> Look {
    let gap = share * 2.0 - 1.0 + (above.height - below.height) * 0.5 * (1.0 - abs(share * 2.0 - 1.0));
    let part = smoothstep(-0.3, 0.3, gap);
    return Look(mix(below.color, above.color, part), mix(below.height, above.height, part),
                mix(below.bump, above.bump, part), mix(below.roughness, above.roughness, part));
}

// Four samples that together are smooth where one texel covers many pixels.
struct Taps {
    low: vec2f,
    high: vec2f,
    share: vec2f,
}
fn taps(at: vec2f, size: vec2f) -> Taps {
    let place = at * size - 0.5;
    let first = floor(place);
    let f = place - first;
    let a = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let b = (4.0 + f * f * (3.0 * f - 6.0)) / 6.0;
    let d = f * f * f / 6.0;
    let c = 1.0 - a - b - d;
    return Taps((first - 0.5 + b / (a + b)) / size, (first + 1.5 + d / (c + d)) / size, c + d);
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let m = materials[MATERIAL];
    var p: Place;
    p.local = in.local;
    p.dx = dpdx(in.local);
    p.dy = dpdy(in.local);
    let turn = mat3_from4(frame.view) * cofactor(mat3_from4(MODEL_MATRIX));
    let upright = normalize(cross(dpdy(in.view_position), dpdx(in.view_position)));
    let cell = m.size / m.cells;
    var uv = in.local.xz / m.size + 0.5;
    // How many cells there are to a pixel.
    let reach = max(length(p.dx.xz / cell), length(p.dy.xz / cell));
    let faceted = m.faceted != 0u && reach < 0.5;
    if faceted {
        // All of a triangle has the color of its middle.
        let place = uv * m.cells;
        let corner = floor(place);
        let part = place - corner;
        uv = (corner + select(2.0 / 3.0, 1.0 / 3.0, part.x + part.y <= 1.0)) / m.cells;
    }
    var land: vec4f;
    var painted: vec4f;
    if reach < 0.4 && !faceted {
        let t = taps(uv, m.cells);
        let a = vec2f(t.high.x, t.low.y);
        let b = vec2f(t.low.x, t.high.y);
        land = mix(
            mix(textureSampleLevel(normals, linear_clamp, t.low, 0.0), textureSampleLevel(normals, linear_clamp, a, 0.0), t.share.x),
            mix(textureSampleLevel(normals, linear_clamp, b, 0.0), textureSampleLevel(normals, linear_clamp, t.high, 0.0), t.share.x),
            t.share.y);
        painted = mix(
            mix(textureSampleLevel(paint, linear_clamp, t.low, 0.0), textureSampleLevel(paint, linear_clamp, a, 0.0), t.share.x),
            mix(textureSampleLevel(paint, linear_clamp, b, 0.0), textureSampleLevel(paint, linear_clamp, t.high, 0.0), t.share.x),
            t.share.y);
    } else {
        let dx = p.dx.xz / m.size;
        let dy = p.dy.xz / m.size;
        land = textureSampleGrad(normals, linear_mipmap_anisotropic_clamp, uv, dx, dy);
        painted = textureSampleGrad(paint, linear_mipmap_anisotropic_clamp, uv, dx, dy);
    }
    p.normal = normalize(land.xyz);
    if m.faceted != 0u {
        let flat_normal = normalize(transpose(mat3_from4(MODEL_MATRIX)) * (transpose(mat3_from4(frame.view)) * upright));
        p.normal = normalize(mix(flat_normal, p.normal, smoothstep(0.25, 0.5, reach)));
    }
    let wide = spots(in.local.xz * 0.05 + 7.3) * 0.6 + spots(in.local.xz * 0.19) * 0.4;
    let small = spots(in.local.xz * 0.83 + 3.1);
    p.soft = smoothstep(0.3, 0.7, wide + (small - 0.5) * 0.16);
    AO = land.w;

    // One material after the other, as they lie over each other. Most of the land shows one or two of them.
    const LEAST = 0.02;
    let ragged = (wide - 0.5) * 0.7 + (small - 0.5) * 0.3;
    let height = in.local.y;
    let path = painted.x;
    let shore = max(smoothstep(0.7, -0.7, height - m.zones.y + ragged * 1.5), painted.y);
    let peak = max(smoothstep(-2.5, 2.5, height - m.zones.x + ragged * 14.0), painted.w);
    let cliff = max(smoothstep(m.steep.x, m.steep.y, p.normal.y + ragged * 0.08) * (1.0 - painted.w), painted.z);
    var look = Look(vec3f(0.0), 0.0, vec3f(0.0), 1.0);
    if max(max(path, shore), max(peak, cliff)) < 1.0 {
        look = level_look(0u, p);
    }
    if shore > LEAST {
        look = covered(look, level_look(2u, p), shore);
    }
    if peak > LEAST {
        look = covered(look, level_look(4u, p), peak);
    }
    if cliff > LEAST {
        look = covered(look, steep_look(3u, p), cliff);
    }
    if path > LEAST {
        look = covered(look, level_look(1u, p), path);
    }
    var color = look.color;
    var bump = look.bump;
    ROUGHNESS = look.roughness;
    if m.faceted != 0u {
        let place = floor(in.local.xz / cell);
        let own = chance(vec2i(place), select(1u, 2u, fract(in.local.x / cell.x) + fract(in.local.z / cell.y) <= 1.0));
        color *= 1.0 + (own - 0.5) * 0.09 * smoothstep(0.5, 0.2, reach);
        bump = vec3f(0.0);
    }
    if in.under > 0.0 {
        // The side of a land that ends: earth in layers.
        let bend = spots(vec2f(in.local.x + in.local.z, in.local.y) * 0.13) * 3.0;
        let line = spots(vec2f(in.local.y * 0.9 + bend, 0.5));
        color = mix(m.colors[3].rgb, m.colors[1].rgb * 0.8, smoothstep(0.25, 0.75, line));
        color = mix(color, m.colors[0].rgb * 0.8, smoothstep(0.5, 0.2, in.under));
        NORMAL = upright;
        AO = 1.0;
    } else {
        NORMAL = normalize(turn * normalize(p.normal + (bump - p.normal * dot(bump, p.normal)) * m.grain));
    }
    ALBEDO = color;
    METALLIC = 0.0;
    SPECULAR = 0.3;
    return soft_lit(vec3f(0.0));
}
