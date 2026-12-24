// Everything flat: images, shapes, layers of tiles and letters. One instance is one quad.
// Colours are multiplied by alpha, and blended as the image files store them.
diagnostic(off, derivative_uniformity);

// Only images without effects. The rest of the shader falls away.
override PLAIN: bool = false;
// The target stores linear light, so the colours have to be made linear first.
override LINEAR: bool = false;

struct Frame {
    size: vec2f,
    // Of a page of the atlas.
    side: f32,
    unused: f32,
    ambient: vec4f,
    paste: vec4f,
}
// a of an image: width of the outline, how far it is dissolved. b: the range of the image, 0 to 1 is once.
// a of a shape: half its size, the radius of its corners, the width of its edge. b: kind, first point, points, width.
// a of tiles: how many cells the quad has. colors: the cell at the upper left, and where its map is.
struct Extra { a: vec4f, b: vec4f, colors: vec4u }

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> extras: array<Extra>;
@group(0) @binding(2) var<storage, read> points: array<vec2f>;
// Where each frame is in the atlas: x and y, width and height, flags.
@group(0) @binding(3) var<storage, read> cuts: array<vec4u>;
@group(0) @binding(4) var<storage, read> maps: array<u32>;
@group(0) @binding(5) var<storage, read> chunks: array<vec4i>;
@group(0) @binding(6) var<storage, read> cells: array<u32>;
@group(1) @binding(0) var atlas: texture_2d_array<f32>;
@group(1) @binding(1) var normals: texture_2d_array<f32>;
@group(1) @binding(2) var letters: texture_2d_array<f32>;
@group(1) @binding(3) var soft: sampler;

const PAGE = 255u;
const SMOOTH = 1u << 11u;
const KIND = 3u << 12u;
const SHAPE = 1u << 12u;
const TILES = 2u << 12u;
const LETTER = 3u << 12u;
const TURNED = 1u << 14u;
const UNLIT = 1u << 15u;
const SHADOWLESS = 1u << 16u;
const ADD = 1u << 17u;
const REPEAT_X = 1u << 18u;
const REPEAT_Y = 1u << 19u;
const NORMALS = 1u << 20u;
const HARD = 1u << 21u;

struct Quad {
    @location(0) corner: vec2f,
    @location(1) x: vec2f,
    @location(2) y: vec2f,
    @location(3) rect: vec4u,
    @location(4) flags: u32,
    @location(5) tint: vec4f,
    @location(6) extra: u32,
}
struct Point {
    @builtin(position) position: vec4f,
    // From 0 to 1 over the quad.
    @location(0) at: vec2f,
    // From 0 to 1 over the image, which can be repeated.
    @location(1) image: vec2f,
    @location(2) @interpolate(flat) rect: vec4f,
    // Texels for one pixel, and the mip.
    @location(3) @interpolate(flat) texels: vec3f,
    // The distance between opposite sides in pixels, and how long the sides are.
    @location(4) @interpolate(flat) size: vec4f,
    // The directions of the sides.
    @location(5) @interpolate(flat) axes: vec4f,
    @location(6) @interpolate(flat) tint: vec4f,
    @location(7) @interpolate(flat) flags: u32,
    @location(8) @interpolate(flat) extra: u32,
}

@vertex
fn quad(q: Quad, @builtin(vertex_index) index: u32) -> Point {
    var out: Point;
    let long = max(vec2f(length(q.x), length(q.y)), vec2f(1e-6));
    let area = max(abs(q.x.x * q.y.y - q.x.y * q.y.x), 1e-6);
    let across = vec2f(area / long.y, area / long.x);
    var at = vec2f(f32(index & 1u), f32(index >> 1u));
    if (q.flags & (TURNED | HARD)) == TURNED {
        // Room for a smooth edge.
        at += (at * 2 - 1) / across;
    }
    var range = vec4f(0, 0, 1, 1);
    if !PLAIN && q.extra > 0u && (q.flags & KIND) == 0u {
        range = extras[q.extra - 1u].b;
    }
    let pixel = q.corner + q.x * at.x + q.y * at.y;
    out.position = vec4f(pixel / frame.size * vec2f(2, -2) + vec2f(-1, 1), 0, 1);
    out.at = at;
    out.image = mix(range.xy, range.zw, at);
    out.rect = vec4f(q.rect);
    let texels = out.rect.zw * (range.zw - range.xy) / across;
    let least = f32(q.flags >> 8u & 7u);
    out.texels = vec3f(texels, clamp(log2(max(texels.x, texels.y)), 0, least));
    out.size = vec4f(across, long);
    out.axes = vec4f(q.x / long.x, q.y / long.y);
    out.tint = q.tint;
    out.flags = q.flags;
    out.extra = q.extra;
    return out;
}

// What a pixel shows, multiplied by alpha. The normal is in the picture, with Y down.
struct Surface { color: vec4f, normal: vec2f }

// Each texel is an even square, and only the pixel on the line between two of them mixes both.
fn sharp(p: vec2f, texels: vec2f, flags: u32) -> vec2f {
    if (flags & SMOOTH) != 0u { return p; }
    if (flags & HARD) != 0u { return floor(p) + 0.5; }
    let seam = floor(p + 0.5);
    return seam + clamp((p - seam) / min(texels, vec2f(1)), vec2f(-0.5), vec2f(0.5));
}
fn turn(n: vec2f, axes: vec4f) -> vec2f {
    return axes.xy * n.x - axes.zw * n.y;
}
// `p` is in texels of the page.
fn sample(p: vec2f, texels: vec3f, flags: u32) -> Surface {
    let q = sharp(p, texels.xy, flags) / frame.side;
    var out: Surface;
    out.color = textureSampleLevel(atlas, soft, q, flags & PAGE, texels.z);
    if (flags & NORMALS) != 0u {
        out.normal = textureSampleLevel(normals, soft, q, flags & PAGE, texels.z).xy * 2 - out.color.a;
    }
    return out;
}
// Never beyond the border of the rectangle, where another image can be.
fn inside(p: vec2f, rect: vec4f, texels: vec3f, flags: u32) -> Surface {
    let half = min(vec2f(0.5 * exp2(texels.z)), rect.zw * 0.5);
    let q = clamp(sharp(p, texels.xy, flags), rect.xy + half, rect.xy + rect.zw - half) / frame.side;
    var out: Surface;
    out.color = textureSampleLevel(atlas, soft, q, flags & PAGE, texels.z);
    if (flags & NORMALS) != 0u {
        out.normal = textureSampleLevel(normals, soft, q, flags & PAGE, texels.z).xy * 2 - out.color.a;
    }
    return out;
}

// How much of the neighbour is in a pixel near a border, for each direction. `half` is how far the border reaches.
fn beyond(at: vec2f, half: vec2f) -> vec2f {
    return max((half - min(at, 1 - at)) / (2 * half), vec2f(0));
}
fn side_of(at: vec2f) -> vec2f {
    return select(vec2f(1), vec2f(-1), at < vec2f(0.5));
}
// How far a border is mixed, as a part of an image: half a pixel, or half a texel if it is enlarged softly.
fn reach(texels: vec2f, size: vec2f, flags: u32) -> vec2f {
    let least = select(vec2f(0), vec2f(1), (flags & SMOOTH) != 0u);
    if (flags & HARD) != 0u { return vec2f(1e-6); }
    return min(0.5 * max(texels, least) / size, vec2f(0.5));
}

fn image(v: Point) -> Surface {
    let extra = extras[v.extra - 1u];
    if (v.flags & SMOOTH) != 0u || extra.a.x <= 0 && extra.a.y <= 0 { return look(v.image, v, extra); }
    // Each texel has its own line and its own grain, so they are mixed only after that. Mostly it is one.
    let p = sharp(v.image * v.rect.zw, v.texels.xy, v.flags) - 0.5;
    let first = floor(p + 1e-3);
    let part = max(p - first, vec2f(0));
    var out: Surface;
    for (var i = 0u; i < 4u; i++) {
        let corner = vec2f(f32(i & 1u), f32(i >> 1u));
        let weights = mix(1 - part, part, corner);
        let weight = weights.x * weights.y;
        if weight > 1e-3 {
            let one = look((first + corner + 0.5) / v.rect.zw, v, extra);
            out.color += one.color * weight;
            out.normal += one.normal * weight;
        }
    }
    return out;
}
fn look(place: vec2f, v: Point, extra: Extra) -> Surface {
    var at = place;
    let repeats = vec2<bool>((v.flags & REPEAT_X) != 0u, (v.flags & REPEAT_Y) != 0u);
    at = select(at, fract(at), repeats);
    var out = inside(v.rect.xy + at * v.rect.zw, v.rect, v.texels, v.flags);
    // The end of the image goes over into its start.
    if any(repeats) {
        let weight = select(vec2f(0), beyond(at, reach(v.texels.xy, v.rect.zw, v.flags)), repeats);
        let other = at - side_of(at);
        if weight.x > 0 {
            let next = inside(v.rect.xy + vec2f(other.x, at.y) * v.rect.zw, v.rect, v.texels, v.flags);
            out = blend(out, next, weight.x);
        }
        if weight.y > 0 {
            let next = inside(v.rect.xy + vec2f(at.x, other.y) * v.rect.zw, v.rect, v.texels, v.flags);
            out = blend(out, next, weight.y);
        }
    }
    let covered = within(at, v);
    out.color *= covered;
    out.normal *= covered;
    out.color = vec4f(out.color.rgb * v.tint.rgb, out.color.a);

    let flash = unpack4x8unorm(extra.colors.x);
    out.color = vec4f(mix(out.color.rgb, flash.rgb * out.color.a, flash.a), out.color.a);
    if extra.a.x > 0 {
        // The nearest pixels of the image within the width of the line.
        var near = 0.0;
        let rings = select(1, 2, extra.a.x > 2);
        for (var ring = 1; ring <= rings; ring++) {
            for (var i = 0; i < 16; i++) {
                let angle = f32(i) * 0.39269908;
                var way = vec2f(cos(angle), sin(angle)) * extra.a.x * f32(ring) / f32(rings);
                if (v.flags & SMOOTH) == 0u { way = round(way); }
                var there = at + way / v.rect.zw;
                there = select(there, fract(there), repeats);
                near = max(near, inside(v.rect.xy + there * v.rect.zw, v.rect, v.texels, v.flags).color.a * within(there, v));
            }
        }
        let line = unpack4x8unorm(extra.colors.y);
        out.color += vec4f(line.rgb, 1) * line.a * near * (1 - out.color.a);
    }
    if extra.a.y > 0 {
        let grain = crumbs(at * v.rect.zw);
        let line = unpack4x8unorm(extra.colors.z);
        let left = extra.a.y * 1.1;
        if grain < left - 0.1 {
            out.color = vec4f(0);
            out.normal = vec2f(0);
        } else if grain < left {
            out.color = vec4f(mix(out.color.rgb, line.rgb * out.color.a, line.a), out.color.a);
        }
    }
    return out;
}
fn blend(a: Surface, b: Surface, weight: f32) -> Surface {
    return Surface(mix(a.color, b.color, weight), mix(a.normal, b.normal, weight));
}
// Whether a place is in the image, with half a pixel for the edge. One that is repeated has no end.
fn within(at: vec2f, v: Point) -> f32 {
    let texels = select(max(v.texels.xy, vec2f(1e-4)), vec2f(1e-4), (v.flags & HARD) != 0u);
    let repeats = vec2<bool>((v.flags & REPEAT_X) != 0u, (v.flags & REPEAT_Y) != 0u);
    let d = select(min(at, 1 - at) * v.rect.zw / texels + 0.5, vec2f(1), repeats);
    return clamp(min(d.x, d.y), 0, 1);
}
fn hash(p: vec2f) -> f32 {
    let q = vec2u(vec2i(p));
    var h = (q.x * 0x9e3779b1u) ^ (q.y * 0x85ebca77u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32((h ^ (h >> 15u)) >> 8u) / 16777216.0;
}
// Clumps of four texels with grains of one.
fn crumbs(p: vec2f) -> f32 {
    let texel = floor(p);
    let at = texel / 4;
    let cell = floor(at);
    let f = smoothstep(vec2f(0), vec2f(1), at - cell);
    let low = mix(hash(cell), hash(cell + vec2f(1, 0)), f.x);
    let high = mix(hash(cell + vec2f(0, 1)), hash(cell + vec2f(1, 1)), f.x);
    return clamp(mix(low, high, f.y) * 0.75 + hash(texel + 71) * 0.25, 0, 0.9999);
}

fn to_line(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let from_a = p - a;
    let line = b - a;
    return length(from_a - line * clamp(dot(from_a, line) / max(dot(line, line), 1e-12), 0, 1));
}
// How far outside of the shape a place is, in pixels.
fn distance_to(extra: Extra, p: vec2f) -> f32 {
    let half = extra.a.xy;
    let kind = u32(extra.b.x);
    if kind == 0u {
        let q = abs(p) - half + extra.a.z;
        return length(max(q, vec2f(0))) + min(max(q.x, q.y), 0) - extra.a.z;
    }
    if kind == 1u {
        // An ellipse, good near its border.
        let near = length(p / half);
        let slope = length(p / (half * half));
        return select(near * (near - 1) / slope, -min(half.x, half.y), slope < 1e-9);
    }
    let first = u32(extra.b.y);
    let count = u32(extra.b.z);
    var near = 1e9;
    if kind == 3u {
        near = distance(p, points[first]);
        for (var i = 1u; i < count; i++) {
            near = min(near, to_line(p, points[first + i - 1u], points[first + i]));
        }
        return near - extra.b.w;
    }
    var is_in = false;
    var a = points[first + count - 1u];
    for (var i = 0u; i < count; i++) {
        let b = points[first + i];
        near = min(near, to_line(p, a, b));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            is_in = !is_in;
        }
        a = b;
    }
    return select(near, -near, is_in);
}
fn shape(v: Point) -> Surface {
    let extra = extras[v.extra - 1u];
    let d = distance_to(extra, (v.at - 0.5) * v.size.zw);
    let fill = unpack4x8unorm(extra.colors.x);
    let edge = unpack4x8unorm(extra.colors.y);
    var outer = clamp(0.5 - d, 0, 1);
    var inner = clamp(0.5 - d - extra.a.w, 0, 1);
    if (v.flags & HARD) != 0u {
        outer = step(d, 0);
        inner = step(d + extra.a.w, 0);
    }
    let color = mix(vec4f(edge.rgb, 1) * edge.a, vec4f(fill.rgb, 1) * fill.a, inner);
    return Surface(color * outer, vec2f(0));
}

fn letter(v: Point) -> Surface {
    // Its rectangle has an empty texel at each side.
    let p = v.rect.xy + v.at * v.rect.zw;
    var a = textureSampleLevel(letters, soft, p / vec2f(textureDimensions(letters)), v.flags & PAGE, 0.0).r;
    if (v.flags & HARD) != 0u { a = step(0.5, a); }
    return Surface(vec4f(v.tint.rgb, 1) * a, vec2f(0));
}

const FLIP_X = 1u << 31u;
const FLIP_Y = 1u << 30u;
const FLIP_LINE = 1u << 29u;
// The number of a tile with its flags, or 0. A map starts with the place and the size of its table of chunks.
fn tile_at(map: u32, cell: vec2i) -> u32 {
    let chunk = cell >> vec2u(5u);
    var h = (u32(chunk.x) * 0x9e3779b1u) ^ (u32(chunk.y) * 0x85ebca77u);
    h ^= h >> 15u;
    for (var i = 0u; i < 64u; i++) {
        let found = chunks[maps[map] + ((h + i) & maps[map + 1u])];
        if found.z < 0 { return 0u; }
        if all(found.xy == chunk) {
            let within = cell & vec2i(31);
            return cells[u32(found.z) * 1024u + u32(within.y * 32 + within.x)];
        }
    }
    return 0u;
}
// `at` counts from the upper left of the cell and can be a little outside.
fn tile(map: u32, cell: vec2i, at: vec2f, v: Point, density: vec2f) -> Surface {
    let code = tile_at(map, cell);
    if code == 0u { return Surface(); }
    // The first cuts are for nothing: a white one, and one for what is missing.
    var index = 1u;
    let number = code >> 16u & 255u;
    if number != 255u { index = maps[map + 2u + number] + (code & 0xffffu) - 1u; }
    let cut = cuts[index];
    let rect = vec4f(vec4u(cut.x & 0xffffu, cut.x >> 16u, cut.y & 0xffffu, cut.y >> 16u));
    let flips = vec2<bool>((code & FLIP_X) != 0u, (code & FLIP_Y) != 0u);
    let swapped = (code & FLIP_LINE) != 0u;
    var p = select(at, 1 - at, flips);
    p = select(p, p.yx, swapped);
    let texels = rect.zw * select(density, density.yx, swapped);
    let flags = cut.z | (v.flags & HARD);
    let mip = clamp(log2(max(texels.x, texels.y)), 0, f32(cut.z >> 8u & 7u));
    var out = inside(rect.xy + p * rect.zw, rect, vec3f(texels, mip), flags);
    out.normal = select(out.normal, out.normal.yx * vec2f(-1), swapped);
    out.normal = select(out.normal, -out.normal, flips);
    return out;
}
fn tiles(v: Point) -> Surface {
    let extra = extras[v.extra - 1u];
    let map = extra.colors.z;
    let place = v.at * extra.a.xy;
    if any(place < vec2f(0)) || any(place >= extra.a.xy) { return Surface(); }
    let whole = vec2i(floor(place));
    let at = place - floor(place);
    let cell = vec2i(bitcast<i32>(extra.colors.x) + whole.x, bitcast<i32>(extra.colors.y) - 1 - whole.y);
    // Cells for one pixel.
    let density = extra.a.xy / v.size.xy;
    var out = tile(map, cell, at, v, density);
    // Two tiles that touch are like two texels of one image, so no line is between them.
    if (v.flags & HARD) == 0u {
        let weight = beyond(at, min(0.5 * max(density, vec2f(extra.a.z)), vec2f(0.5)));
        let side = side_of(at);
        let step = vec2i(side) * vec2i(1, -1);
        if weight.x > 0 {
            out = blend(out, tile(map, cell + vec2i(step.x, 0), at - vec2f(side.x, 0), v, density), weight.x);
        }
        if weight.y > 0 {
            var other = tile(map, cell + vec2i(0, step.y), at - vec2f(0, side.y), v, density);
            if weight.x > 0 {
                other = blend(other, tile(map, cell + step, at - side, v, density), weight.x);
            }
            out = blend(out, other, weight.y);
        }
    }
    out.color = vec4f(out.color.rgb * v.tint.rgb, out.color.a);
    return out;
}

fn surface(v: Point) -> Surface {
    var out: Surface;
    let kind = v.flags & KIND;
    if PLAIN || kind == 0u && v.extra == 0u {
        out = sample(v.rect.xy + v.image * v.rect.zw, v.texels, v.flags);
        out.color = vec4f(out.color.rgb * v.tint.rgb, out.color.a);
    } else if kind == 0u {
        out = image(v);
    } else if kind == SHAPE {
        out = shape(v);
    } else if kind == TILES {
        out = tiles(v);
    } else {
        out = letter(v);
    }
    var covered = v.tint.a;
    if (v.flags & (TURNED | HARD)) == TURNED {
        let d = min(v.at, 1 - v.at) * v.size.xy + 0.5;
        covered *= clamp(min(d.x, d.y), 0, 1);
    }
    out.color *= covered;
    out.normal = turn(out.normal, v.axes) * covered;
    return out;
}

fn stored(color: vec4f) -> vec4f {
    if !LINEAR || color.a <= 0 { return color; }
    let c = color.rgb / color.a;
    return vec4f(select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045)) * color.a, color.a);
}

@fragment
fn direct(v: Point) -> @location(0) vec4f {
    var color = stored(surface(v).color);
    if (v.flags & ADD) != 0u { color.a = 0; }
    return color;
}

struct Lit {
    // What lamps make bright.
    @location(0) color: vec4f,
    // xy: the normal. z: how much no shadow falls on.
    @location(1) normal: vec4f,
    // What is bright by itself.
    @location(2) glow: vec4f,
}
@fragment
fn lit(v: Point) -> Lit {
    let s = surface(v);
    let a = select(s.color.a, 0.0, (v.flags & ADD) != 0u);
    let nothing = vec4f(0, 0, 0, a);
    let color = vec4f(s.color.rgb, a);
    let unlit = (v.flags & UNLIT) != 0u;
    let free = select(0.0, a, (v.flags & SHADOWLESS) != 0u);
    return Lit(
        select(color, nothing, unlit),
        vec4f(s.normal * 0.5 + 0.5 * a, free, a),
        select(nothing, color, unlit),
    );
}
