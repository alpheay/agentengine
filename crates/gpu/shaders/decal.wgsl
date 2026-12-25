//! pass=transparent blend=mix cull=front depth=read reads=scene
// Pictures and signs on whatever is there. Each copy is a box, and what lies in it gets the color of the place where the
// box is seen from above. Draw them before everything else that blends.
#include "include/spatial.wgsl"
#include "include/soft.wgsl"

struct Material {
    // See `Mark` in the crate `land`, in its order. Pictures come after them.
    shape: u32,
    // Sizes of the shape in metres, or shares of it.
    numbers: vec4f,
    soft: f32,
    roughness: f32,
    glow: f32,
    // The cosine of the slope where it ends.
    angle: f32,
    bumpy: u32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var bumps: texture_2d<f32>;

const FOG = true;
const DIFFUSE = DIFFUSE_BURLEY;
const SPECULAR_LIGHT = true;
const SHADOWS = true;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) draw: u32,
    @location(1) @interpolate(flat) color: vec4f,
    // Its sides in metres, half of its depth, and its own chance.
    @location(2) @interpolate(flat) size: vec4f,
    // Rows of the way from the camera into the box, whose sides go from -0.5 to 0.5.
    @location(3) @interpolate(flat) x: vec4f,
    @location(4) @interpolate(flat) y: vec4f,
    @location(5) @interpolate(flat) z: vec4f,
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    place_vertex();
    let m = MODELVIEW_MATRIX;
    let back = transpose(cofactor(mat3_from4(m))) * (1.0 / determinant(mat3_from4(m)));
    let moved = -(back * m[3].xyz);
    let rows = transpose(back);
    return Varyings(clip_position(), DRAW, COLOR, INSTANCE_CUSTOM,
        vec4f(rows[0], moved.x), vec4f(rows[1], moved.y), vec4f(rows[2], moved.z));
}

fn depth_at(pixel: vec2i) -> f32 {
    return textureLoad(scene_depth_texture, clamp(pixel, vec2i(0), vec2i(frame.viewport) - 1), 0).r;
}
fn seen(pixel: vec2i, depth: f32) -> vec3f {
    return view_position(vec4f(vec2f(pixel) + 0.5, max(depth, 1e-7), 1.0));
}

fn chance(at: vec2i, which: u32) -> f32 {
    var h = u32(at.x) * 0x8da6b343u ^ u32(at.y) * 0xd8163841u ^ which * 0xcb1ab31fu;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32((h ^ (h >> 15u)) >> 8u) * (1.0 / 16777216.0);
}
fn spots(at: vec2f, which: u32) -> f32 {
    let cell = floor(at);
    let part = at - cell;
    let soft = part * part * (3.0 - 2.0 * part);
    let c = vec2i(cell);
    let top = mix(chance(c, which), chance(c + vec2i(1, 0), which), soft.x);
    let below = mix(chance(c + vec2i(0, 1), which), chance(c + vec2i(1, 1), which), soft.x);
    return mix(top, below, soft.y);
}
// Around a circle, without a seam.
fn ragged(way: vec2f, count: f32, which: u32) -> f32 {
    return spots(way * count + 40.0, which) * 0.65 + spots(way * count * 2.3 + 80.0, which) * 0.35;
}

// To a line between two points.
fn to_line(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let along = b - a;
    return length(p - a - along * saturate(dot(p - a, along) / dot(along, along)));
}
fn to_box(p: vec2f, half: vec2f) -> f32 {
    let q = abs(p) - half;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0);
}

struct Mark {
    alpha: f32,
    // How much lighter than the color: 0 is the color itself, 1 is white, -1 is black.
    light: f32,
}

// `p` is in metres from the middle, with -y ahead. `pixel` is as wide as what a pixel shows there.
fn mark(m: Material, p: vec2f, half: vec2f, pixel: f32, own: f32) -> Mark {
    let radius = min(half.x, half.y);
    // Round shapes follow the sides of an oblong box.
    let q = p / half * radius;
    let far = length(q);
    let way = q / max(far, 1e-5);
    let edge = max(m.soft, pixel * 1.4) * 0.5;
    let n = m.numbers;
    let which = u32(own * 997.0);
    // The outline must not leave the box.
    let outer = far - radius + edge;
    switch m.shape {
        case 0u: {
            let t = saturate(1.0 - far * far / (radius * radius));
            return Mark(t * t, 0.0);
        }
        case 1u: { return Mark(smoothstep(edge, -edge, outer), 0.0); }
        case 2u: {
            let ring = abs(outer + n.x * 0.5) - n.x * 0.5;
            return Mark(max(smoothstep(edge, -edge, ring), n.y * smoothstep(edge, -edge, outer)), 0.0);
        }
        case 3u: {
            let half_turn = min(n.x, 3.14159);
            let turn = abs(atan2(q.x, -q.y));
            let side = vec2f(sin(half_turn), -cos(half_turn));
            let mirrored = vec2f(abs(q.x), q.y);
            // Inside it is less than nothing.
            let beside = length(mirrored - side * max(dot(mirrored, side), 0.0)) * select(1.0, -1.0, turn < half_turn);
            let whole = half_turn > 3.13;
            var area = max(outer, n.y * radius - far);
            area = select(max(area, beside), area, whole);
            let line = abs(area + n.z * 0.5) - n.z * 0.5;
            return Mark(max(smoothstep(edge, -edge, line), n.w * smoothstep(edge, -edge, area)), 0.0);
        }
        case 4u: {
            // From the tip ahead to the end behind.
            let long = half.y * 2.0 - edge * 2.0;
            let at = p.y + half.y - edge;
            let head = long * n.x;
            let wide = half.x - edge;
            let slope = normalize(vec2f(head, -wide));
            let tip = max(dot(vec2f(abs(p.x), at), slope), at - head);
            let shaft = max(abs(p.x) - wide * n.y, max(head * 0.5 - at, at - long));
            return Mark(smoothstep(edge, -edge, min(tip, shaft)), 0.0);
        }
        case 5u: {
            let end = half - n.x * 0.5 - edge;
            let line = to_line(abs(p), vec2f(0.0), end) - n.x * 0.5;
            return Mark(smoothstep(edge, -edge, line), 0.0);
        }
        case 6u: {
            let area = to_box(p, half - edge);
            var line = abs(area + n.x * 0.5) - n.x * 0.5;
            // Open in the middle of each side.
            let across = select(abs(p.x) / half.x, abs(p.y) / half.y, abs(p.x) / half.x > abs(p.y) / half.y);
            line = max(line, (n.z - across) * radius);
            return Mark(max(smoothstep(edge, -edge, line), n.y * smoothstep(edge, -edge, area)), 0.0);
        }
        case 7u: {
            let wild = n.x;
            let reach = radius * (0.68 - 0.3 * wild + (0.28 + 0.5 * wild) * (ragged(way, 1.3 + 1.6 * wild, which) - 0.25));
            var area = far - max(reach, radius * 0.2);
            for (var i = 0; i < 9; i++) {
                let turn = (f32(i) + chance(vec2i(i, 1), which)) * 0.6981;
                let out = radius * (0.6 + 0.32 * chance(vec2i(i, 2), which));
                let size = radius * 0.075 * wild * chance(vec2i(i, 3), which) * 1.6;
                area = min(area, length(q - out * vec2f(cos(turn), sin(turn))) - size);
            }
            let rim = smoothstep(-0.1 * radius, 0.0, area) * 0.12;
            return Mark(smoothstep(edge, -edge, area), rim);
        }
        case 8u: {
            // Soot flies out in rays.
            let t = far / radius;
            let rays = ragged(way, 4.5, which);
            let cloud = spots(q / radius * 3.0 + 9.0, which) * 0.5 + spots(q / radius * 7.0 + 3.0, which) * 0.5;
            let soot = saturate(1.15 - t * (1.05 + 0.75 * (1.0 - rays)) - (cloud - 0.5) * 0.5 * t);
            let ash = smoothstep(0.34, 0.1, t + (cloud - 0.5) * 0.25);
            return Mark(smoothstep(0.0, 0.75, soot) * smoothstep(1.0, 0.86, t), ash * 0.16);
        }
        case 9u: {
            let t = far / radius;
            let rough = ragged(way, 2.4, which);
            let hole = smoothstep(0.32, 0.26, t + (rough - 0.5) * 0.1);
            let rim = smoothstep(0.86, 0.6, t + (rough - 0.5) * 0.7);
            let crack = smoothstep(0.06, 0.02, abs(fract((atan2(way.y, way.x) / 6.2831853 + own) * 5.0 + rough * 0.4) - 0.5) * t)
                * smoothstep(1.0, 0.5, t);
            return Mark(max(hole, max(rim * 0.75, crack * 0.8)), mix(mix(0.0, 0.42, rim), 0.0, max(hole, crack * 0.7)));
        }
        case 10u: {
            // A sole: ball, arch and heel, with a profile.
            let s = vec2f(p.x * n.x, p.y) / half;
            let bend = s.x + 0.12 * (1.0 - s.y * s.y);
            let ball = length(vec2f(bend, (s.y + 0.42) * 1.15) / vec2f(0.86, 0.62)) - 1.0;
            let heel = length(vec2f(s.x + 0.05, s.y - 0.66) / vec2f(0.6, 0.32)) - 1.0;
            let arch = to_box(vec2f(s.x + 0.14, s.y - 0.2), vec2f(0.34, 0.36));
            let area = min(min(ball, heel), arch) * radius * 0.6;
            let profile = smoothstep(0.25, 0.4, abs(fract(s.y * 6.0) - 0.5)) * smoothstep(0.1 * radius, 0.02 * radius, pixel);
            let gap = smoothstep(0.02, 0.06, abs(s.y - 0.27));
            return Mark(smoothstep(edge, -edge, area) * (1.0 - 0.45 * profile) * mix(0.4, 1.0, gap), 0.0);
        }
        default: { return Mark(1.0, 0.0); }
    }
}

struct Painted {
    @location(0) color: vec4f,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fs(in: Varyings) -> Painted {
    let pixel = vec2i(in.clip.xy);
    let depth = depth_at(pixel);
    if depth <= 0.0 {
        discard;
    }
    let center = seen(pixel, depth);
    let into = mat3x4f(in.x, in.y, in.z);
    let at = vec4f(center, 1.0) * into;
    if any(abs(at) > vec3f(0.5)) {
        discard;
    }
    // The surface there, from its neighbours in the picture: of two the one that lies on the same.
    let west = depth_at(pixel - vec2i(1, 0));
    let east = depth_at(pixel + vec2i(1, 0));
    let north = depth_at(pixel - vec2i(0, 1));
    let south = depth_at(pixel + vec2i(0, 1));
    let left = abs(depth - west) < abs(east - depth);
    let above = abs(depth - north) < abs(south - depth);
    let x = select(seen(pixel + vec2i(1, 0), east) - center, center - seen(pixel - vec2i(1, 0), west), left);
    let y = select(seen(pixel + vec2i(0, 1), south) - center, center - seen(pixel - vec2i(0, 1), north), above);
    let normal = normalize(cross(y, x));

    load_fragment(in.draw, in.clip, center, true);
    let m = materials[MATERIAL];
    let up = normalize(in.y.xyz);
    let facing = dot(normal, up);
    var alpha = in.color.a * smoothstep(m.angle, min(m.angle + 0.1, 1.0), facing);
    alpha *= smoothstep(0.5, 0.4, abs(at.y));
    if alpha <= 0.0 {
        discard;
    }
    let dx = (vec4f(x, 0.0) * into).xz;
    let dy = (vec4f(y, 0.0) * into).xz;
    let size = in.size.xy;
    let wide = max(length(dx * size), length(dy * size));
    var color = in.color.rgb;
    NORMAL = normal;
    if m.shape > 10u {
        let texel = textureSampleGrad(picture, linear_mipmap_anisotropic_clamp, at.xz + 0.5, dx, dy);
        color *= texel.rgb;
        alpha *= texel.a;
    } else {
        let own = mark(m, at.xz * size, size * 0.5, wide, in.size.w);
        alpha *= own.alpha;
        color = select(mix(color, vec3f(1.0), own.light), color * (1.0 + own.light), own.light < 0.0);
    }
    if m.bumpy != 0u {
        let slope = textureSampleGrad(bumps, linear_mipmap_repeat, at.xz + 0.5, dx, dy).xy * 2.0 - 1.0;
        let right = normalize(in.x.xyz - normal * dot(in.x.xyz, normal));
        NORMAL = normalize(normal * sqrt(max(1.0 - dot(slope, slope), 0.05)) + right * slope.x + cross(normal, right) * slope.y);
    } else if m.roughness < 0.25 {
        // What is wet lies level, whatever is below it.
        NORMAL = normalize(mix(normal, up, 1.0 - m.roughness * 4.0));
    }
    if alpha < 0.002 {
        discard;
    }
    ALBEDO = color * (1.0 - min(m.glow, 1.0));
    ALPHA = alpha;
    ROUGHNESS = m.roughness;
    METALLIC = 0.0;
    SPECULAR = mix(0.5, 0.2, m.roughness);
    // All samples of this surface, and none of what stands before it.
    let slope = max(min(abs(depth - west), abs(east - depth)), min(abs(depth - north), abs(south - depth)));
    return Painted(soft_lit(srgb_to_linear(color) * m.glow), min(depth * 1.00002 + slope * 1.1, 1.0));
}
