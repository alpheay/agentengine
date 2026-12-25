// A surface with all that a `Material` of a scene can ask for beyond `soft.wgsl`: more pictures, a second layer,
// mapping from three sides, movement and water on it. The shaders bring `blow()`: `sway()` in the wind, or nothing.
#include "spatial.wgsl"
#include "soft.wgsl"
#include "floating_origin.wgsl"
#include "noise.wgsl"

struct Material {
    // These are constants of the pipeline too, so that a surface pays only for what it uses.
    // 0 is the UV of the mesh, 1 the world and 2 the axes of the thing itself.
    mapping: u32,
    // 1 has lighter and darker places, 2 also turns and shifts the pictures.
    vary: u32,
    // 1 lies on top, 2 in the joints, 3 in patches, 4 where the mesh is painted red, 5 where a mask is white.
    over: u32,
    // A bit for each: normal, orm, emission, height, picture and normal of the second layer.
    pictures: u32,
    wets: u32,

    unshaded: u32,
    alone: u32,
    normal_strength: f32,
    tint: vec4f,
    surface: vec4f,
    // Metres that the pictures cover, and how far they move in a second.
    tile: f32,
    wet: f32,
    flow: vec2f,
    // The second layer: its color and roughness, then metres, amount, softness of its edge and size of its patches.
    over_color: vec4f,
    over_numbers: vec4f,
    // How much of the wind a vertex feels: a plane through the mesh that is 0 at its foot and 1 at its top.
    rise: vec4f,
    // Metres, speed, and the direction in the world.
    sway: vec4f,
    // Its paint says it instead.
    painted: u32,
    // Of glass: how much it bends what is behind it.
    bend: f32,
    // A pixel with less alpha is not there.
    alpha_cut: f32,
}
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var albedo_texture: texture_2d<f32>;
@group(1) @binding(2) var normal_texture: texture_2d<f32>;
@group(1) @binding(3) var orm_texture: texture_2d<f32>;
@group(1) @binding(4) var emission_texture: texture_2d<f32>;
@group(1) @binding(5) var height_texture: texture_2d<f32>;
@group(1) @binding(6) var over_texture: texture_2d<f32>;
@group(1) @binding(7) var over_normal_texture: texture_2d<f32>;
@group(1) @binding(8) var mask_texture: texture_2d<f32>;

// A pipeline that does not know them asks the material.
const ASK = 999u;
override MAPPING: u32 = 999u;
override VARY: u32 = 999u;
override OVER: u32 = 999u;
override PICTURES: u32 = 999u;
override WETS: u32 = 999u;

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
    @location(4) mesh_color: vec4f,
    @location(5) @interpolate(flat) custom: vec4f,
    // Metres in the scene, or along the axes of the thing itself. The last number is the red paint of the mesh.
    @location(6) place: vec4f,
    // The normal on the same axes.
    @location(7) axis: vec3f,
}

// Leans with gusts that cross the world, and flutters a little.
fn sway(paint: f32) {
    let m = materials[MATERIAL];
    let part = saturate(select(dot(m.rise.xyz, POSITION.xyz) + m.rise.w, paint, m.painted != 0u));
    if part <= 0.0 {
        return;
    }
    let along = m.sway.zw;
    let root = MODEL_MATRIX[3].xyz;
    let gust = world_phase(root, vec3f(along.x, 0.0, along.y) * 0.35, TAU);
    let own = world_phase(root, vec3f(2.7, 0.0, 3.9), TAU);
    let time = frame.time * m.sway.y;
    let lean = 0.35 + 0.4 * sin(time * 1.3 - gust) + 0.25 * sin(time * 2.9 - gust * 2.0 + own);
    let place = (MODEL_MATRIX * vec4f(POSITION.xyz, 1.0)).xyz - root;
    let shiver = sin(time * 6.1 + own + dot(place, vec3f(5.0, 3.0, 4.0))) * 0.12;
    let bend = m.sway.x * part * part;
    let away = vec3f(along.x, 0.0, along.y) * lean + vec3f(along.y, 0.0, -along.x) * shiver;
    // A stem does not grow when it leans.
    let moved = away * bend - vec3f(0.0, dot(away, away) * bend * bend * 0.5 / max(place.y, 0.2), 0.0);
    VERTEX += mat3_from4(frame.view) * moved;
}

@vertex
fn vs(in: VertexIn) -> Varyings {
    load_vertex(in);
    POSITION = vec4f(VERTEX, 1.0);
    let m = materials[MATERIAL];
    let linear = mat3_from4(MODEL_MATRIX);
    var place = (MODEL_MATRIX * vec4f(VERTEX, 1.0)).xyz;
    var axis = vec3f(0.0);
    if m.mapping == 2u {
        let size = vec3f(length(linear[0]), length(linear[1]), length(linear[2]));
        place = VERTEX * size;
        axis = NORMAL / max(size, vec3f(1e-6));
    }
    place_vertex();
    if m.mapping != 2u {
        axis = mat3_from4(frame.inv_view) * NORMAL;
    }
    blow(in.color.r);
    return Varyings(
        clip_position(), DRAW, VERTEX, NORMAL, UV, COLOR, INSTANCE_CUSTOM, vec4f(place, in.color.r), axis);
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    load_vertex(in);
    POSITION = vec4f(VERTEX, 1.0);
    place_vertex();
    blow(in.color.r);
    return shadow_position();
}

struct Holes {
    @builtin(position) clip: vec4f,
    @location(0) mesh_uv: vec2f,
}

@vertex
fn vs_cut(in: VertexIn) -> Holes {
    load_vertex(in);
    POSITION = vec4f(VERTEX, 1.0);
    place_vertex();
    blow(in.color.r);
    return Holes(shadow_position(), UV);
}

// Small levels of a picture mix leaves with the holes between them, so that a tree would lose its leaves with the
// distance. They count as more for that.
fn is_hole(uv: vec2f) -> bool {
    let size = vec2f(textureDimensions(albedo_texture));
    let step = max(length(dpdx(uv) * size), length(dpdy(uv) * size));
    let alpha = textureSample(albedo_texture, linear_mipmap_anisotropic_repeat, uv).a;
    return alpha * (1.0 + 0.25 * max(log2(max(step, 1e-6)), 0.0)) < materials[MATERIAL].alpha_cut;
}

// The normal of the back, mirrored in the plane of the leaf. One that points up along the leaf, as many trees have it
// so that they look round, stays.
fn other_side(normal: vec3f, face: vec3f) -> vec3f {
    return normal - face * (2.0 * dot(normal, face));
}

@fragment
fn fs_cut(in: Holes) {
    if is_hole(in.mesh_uv) {
        discard;
    }
}

fn pick(fixed: u32, own: u32) -> u32 {
    if fixed == ASK {
        return own;
    }
    return fixed;
}

// Where a picture is looked up, and how that changes to the next pixels.
struct Spot {
    uv: vec2f,
    dx: vec2f,
    dy: vec2f,
}
// What the pictures say about a point.
struct Found {
    color: vec3f,
    // How the bumps tilt the surface, in view space.
    slope: vec3f,
    orm: vec3f,
    light: vec3f,
    height: f32,
}

fn texel(image: texture_2d<f32>, at: Spot) -> vec4f {
    return textureSampleGrad(image, linear_mipmap_anisotropic_repeat, at.uv, at.dx, at.dy);
}
fn moved(at: Spot, by: vec2f) -> Spot {
    return Spot(at.uv + by, at.dx, at.dy);
}
fn scaled(at: Spot, by: f32) -> Spot {
    return Spot(at.uv * by, at.dx * by, at.dy * by);
}

// The screen and the surface: what a step to the next pixel is in view space, and the way back.
struct Ground {
    normal: vec3f,
    right: vec3f,
    down: vec3f,
}

// Bumps as a tilt of the normal. The directions of the picture follow from its place on the screen, so any
// mapping works and the mesh needs no tangents. Green points up in the picture.
fn tilt(bump: vec2f, at: Spot, ground: Ground) -> vec3f {
    let along = ground.right * at.dx.x + ground.down * at.dy.x;
    let across = ground.right * at.dx.y + ground.down * at.dy.y;
    let slope = bump * 2.0 - 1.0;
    let up = sqrt(max(1.0 - dot(slope, slope), 0.05));
    return (along * (slope.x / max(length(along), 1e-12)) - across * (slope.y / max(length(across), 1e-12))) / up;
}

// The pictures of the first layer.
fn first_layer(at: Spot, ground: Ground, pictures: u32) -> Found {
    var found = Found(texel(albedo_texture, at).rgb, vec3f(0.0), vec3f(1.0), vec3f(1.0), 0.5);
    if (pictures & 1u) != 0u {
        found.slope = tilt(texel(normal_texture, at).xy, at, ground);
    }
    if (pictures & 2u) != 0u {
        found.orm = texel(orm_texture, at).rgb;
    }
    if (pictures & 4u) != 0u {
        found.light = texel(emission_texture, at).rgb;
    }
    if (pictures & 8u) != 0u {
        found.height = texel(height_texture, at).r;
    }
    return found;
}
fn second_layer(at: Spot, ground: Ground, pictures: u32) -> Found {
    var found = Found(vec3f(1.0), vec3f(0.0), vec3f(1.0), vec3f(0.0), 0.5);
    if (pictures & 16u) != 0u {
        found.color = texel(over_texture, at).rgb;
    }
    if (pictures & 32u) != 0u {
        found.slope = tilt(texel(over_normal_texture, at).xy, at, ground);
    }
    return found;
}
fn layer(second: bool, at: Spot, ground: Ground, pictures: u32) -> Found {
    if second {
        return second_layer(at, ground, pictures);
    }
    return first_layer(at, ground, pictures);
}
fn mix_found(a: Found, b: Found, by: f32) -> Found {
    return Found(mix(a.color, b.color, by), mix(a.slope, b.slope, by), mix(a.orm, b.orm, by),
                 mix(a.light, b.light, by), mix(a.height, b.height, by));
}

// One of the turned and shifted copies of a picture.
fn copy_of(at: Spot, number: i32) -> Spot {
    let chance = scatter2(vec3i(number, 7, 3));
    let turn = chance.x * TAU;
    let rotate = mat2x2f(cos(turn), sin(turn), -sin(turn), cos(turn));
    return Spot(rotate * at.uv + chance.yx * 7.31, rotate * at.dx, rotate * at.dy);
}

// The pictures at a place on them, without visible repetition if somebody asked for that.
fn spread(second: bool, at: Spot, ground: Ground, pictures: u32, vary: u32) -> Found {
    if vary == 0u {
        return layer(second, at, ground, pictures);
    }
    var found: Found;
    if vary == 2u {
        // Hills choose the copy. Most of the ground lies in one, and only where two meet both are read.
        let choice = hills2(at.uv * 0.5, 32) * 7.0;
        let number = i32(floor(choice));
        let part = choice - floor(choice);
        if part <= 0.3 {
            found = layer(second, copy_of(at, number), ground, pictures);
        } else if part >= 0.7 {
            found = layer(second, copy_of(at, number + 1), ground, pictures);
        } else {
            let a = layer(second, copy_of(at, number), ground, pictures);
            let b = layer(second, copy_of(at, number + 1), ground, pictures);
            // What is brighter goes first, so that the seam follows the stones and leaves.
            let lead = dot(b.color - a.color, vec3f(0.33)) * 0.6 * (1.0 - abs(part - 0.5) * 5.0);
            found = mix_found(a, b, smoothstep(0.3, 0.7, part + lead));
        }
    } else {
        found = layer(second, at, ground, pictures);
    }
    let wide = hills2(at.uv * 0.25 + 3.7, 16) + 0.5 * hills2(at.uv, 64);
    found.color *= 1.0 + (wide - 0.75) * 0.32;
    return found;
}

// The place on the pictures for one of the three axes, as somebody sees it who looks at that side: right is right.
fn side_of(place: vec3f, axis: i32, sign: f32) -> vec2f {
    if axis == 0 {
        return vec2f(-place.z * sign, -place.y);
    }
    if axis == 1 {
        return vec2f(place.x, place.z * sign);
    }
    return vec2f(place.x * sign, -place.y);
}

struct Place {
    uv: Spot,
    at: vec3f,
    dx: vec3f,
    dy: vec3f,
    // How much each of the three sides counts.
    sides: vec3f,
    axis: vec3f,
}

fn covered(second: bool, place: Place, ground: Ground, tile: f32, still: bool, mapping: u32, pictures: u32,
           vary: u32) -> Found {
    let m = materials[MATERIAL];
    let drift = select(-fract(m.flow * (frame.time / tile)), vec2f(0.0), still);
    if mapping == 0u {
        return spread(second, moved(scaled(place.uv, m.tile / tile), drift), ground, pictures, vary);
    }
    // In the world, whole periods of the origin go first.
    let start = select(vec3f(0.0), mod3(frame.origin, vec3f(tile * 64.0)), mapping == 1u);
    var found = Found(vec3f(0.0), vec3f(0.0), vec3f(0.0), vec3f(0.0), 0.0);
    for (var i = 0; i < 3; i++) {
        let share = place.sides[i];
        if share <= 0.0 {
            continue;
        }
        let sign = select(-1.0, 1.0, place.axis[i] >= 0.0);
        let at = Spot(side_of(place.at + start, i, sign) / tile + drift, side_of(place.dx, i, sign) / tile,
                      side_of(place.dy, i, sign) / tile);
        let one = spread(second, at, ground, pictures, vary);
        found = Found(found.color + one.color * share, found.slope + one.slope * share, found.orm + one.orm * share,
                      found.light + one.light * share, found.height + one.height * share);
    }
    return found;
}

// How the surface is where the light falls on it. Sets NORMAL, ALBEDO, METALLIC, ROUGHNESS and AO, and gives its
// own light.
fn rich_surface(in: Varyings) -> vec3f {
    let m = materials[MATERIAL];
    let mapping = pick(MAPPING, m.mapping);
    let vary = pick(VARY, m.vary);
    let over = pick(OVER, m.over);
    let pictures = pick(PICTURES, m.pictures);
    let wets = pick(WETS, m.wets);

    // Before any branch, as derivatives have to be.
    var place: Place;
    place.uv = Spot(in.mesh_uv, dpdx(in.mesh_uv), dpdy(in.mesh_uv));
    place.at = in.place.xyz;
    place.dx = dpdx(in.place.xyz);
    place.dy = dpdy(in.place.xyz);
    place.axis = normalize(in.axis);
    let right = dpdx(in.view_position);
    let down = dpdy(in.view_position);
    let plain = normalize(in.view_normal);
    var ground: Ground;
    ground.normal = plain;
    ground.right = cross(down, plain);
    ground.down = cross(plain, right);
    let area = dot(right, ground.right);
    ground.right *= sign(area);
    ground.down *= sign(area);
    if mapping != 0u {
        let near = max(abs(place.axis) - 0.25, vec3f(0.0));
        let sharp = near * near * near;
        let sides = max(sharp / dot(sharp, vec3f(1.0)) - 0.02, vec3f(0.0));
        place.sides = sides / dot(sides, vec3f(1.0));
    }
    let up = dot(plain, frame.view[1].xyz);

    var found = covered(false, place, ground, m.tile, false, mapping, pictures, vary);
    var tone = in.mesh_color.rgb;
    var metal = in.custom.x;
    var rough = in.custom.y;
    var light = vec3f(in.custom.zw, in.mesh_color.a);
    if m.alone != 0u {
        tone *= m.tint.rgb;
        metal = m.surface.x;
        rough = m.surface.y;
        light = vec3f(m.surface.zw, m.tint.a);
    }
    if over == 4u {
        // The paint chooses the layer and is no color.
        tone = select(tone, m.tint.rgb, m.alone != 0u);
    }
    var color = found.color * tone;
    if (pictures & 2u) != 0u {
        // 0.6 is what a material has if nobody says anything.
        rough = saturate(rough / 0.6 * found.orm.g);
        metal = max(metal, found.orm.b);
        AO = found.orm.r;
    }
    if (pictures & 4u) != 0u {
        light *= srgb_to_linear(found.light);
    }
    var slope = found.slope * m.normal_strength;

    if over != 0u {
        let amount = m.over_numbers.y;
        let soft = max(m.over_numbers.z, 0.01);
        let size = m.over_numbers.w;
        var there = 0.0;
        if over == 1u {
            // Bumps that face up get it first, and the high ones of a picture before the low ones.
            let bumpy = dot(normalize(plain - slope * 0.6), frame.view[1].xyz);
            there = bumpy + (found.height - 0.5) * 0.35;
            let edge = 1.05 - amount * 1.35;
            there = smoothstep(edge - soft * 0.5, edge + soft * 0.5, there);
        } else if over == 2u {
            let edge = amount * (1.0 + soft) - soft * 0.5;
            there = 1.0 - smoothstep(edge - soft * 0.5, edge + soft * 0.5, found.height);
        } else {
            let start = select(vec3f(0.0), mod3(frame.origin, vec3f(size * 64.0)), mapping != 2u);
            let at = (in.place.xyz + start) / size;
            if over == 3u {
                there = hills3(at, 64) * 0.65 + hills3(at * 4.0, 256) * 0.35;
            } else if over == 4u {
                there = in.place.w;
            } else {
                // Once over the UV of the mesh, or every so many metres.
                var spot = scaled(place.uv, m.tile / size);
                if mapping != 0u {
                    spot = Spot(at.xz, place.dx.xz / size, place.dy.xz / size);
                }
                there = texel(mask_texture, spot).r;
            }
            let edge = 1.0 + soft * 0.5 - amount * (1.0 + soft);
            there = smoothstep(edge - soft * 0.5, edge + soft * 0.5, there + (found.height - 0.5) * 0.35 * soft);
        }
        if there > 0.0 {
            let second = covered(true, place, ground, m.over_numbers.x, true, mapping, pictures, vary);
            color = mix(color, second.color * m.over_color.rgb, there);
            slope = mix(slope, second.slope * m.normal_strength, there);
            rough = mix(rough, m.over_color.a, there);
            metal *= 1.0 - there;
            AO = mix(AO, 1.0, there);
            light *= 1.0 - there;
        }
    }

    if wets != 0u {
        // Water makes what soaks it up darker and smoother, and stands in the low places of a floor.
        let start = mod3(frame.origin, vec3f(256.0));
        let world = (mat3_from4(frame.inv_view) * in.view_position) + frame.camera + start;
        let low = 0.75 * hills2(world.xz / 4.0, 64) + 0.25 * hills2(world.xz, 256) + (found.height - 0.5) * 0.25;
        let pool = smoothstep(0.0, 0.1, m.wet * 0.75 - low) * smoothstep(0.94, 0.985, up);
        let damp = saturate(m.wet * 1.6) * (1.0 - metal);
        color *= mix(1.0, 0.74, damp * saturate(rough * 1.5));
        rough = mix(rough * mix(1.0, 0.55, saturate(m.wet * 1.6)), 0.07, pool);
        slope *= 1.0 - pool;
        // Standing water is dark and shows the sky. More of it than real water, so that one sees it from above.
        color *= mix(1.0, 0.62, pool);
        SPECULAR = mix(SPECULAR, 0.85, pool);
        AO = mix(AO, 1.0, pool);
    }

    ALBEDO = color;
    METALLIC = metal;
    ROUGHNESS = rough;
    NORMAL = normalize(plain + slope);
    return light;
}
