//! pass=screen
// Smooths the steps in a finished picture, whatever they come from: the edges of shapes, holes in a texture, a shadow
// or a highlight. Nothing is drawn over it before, so text and the interface stay as they are.
//
// This follows "SMAA: Enhanced Subpixel Morphological Antialiasing" (Jimenez, Echevarria, Sousa and Gutierrez, 2012),
// without its pictures of areas: `steps` finds where neighbours differ, `shares` follows each step to both of its ends
// and works out which part of the pixel the straight line between them cuts off, and `mix_steps` gives that part to
// the neighbour.

// For a picture from several samples for each pixel: a slope of two steps in a row is an edge that they have smoothed.
override SAMPLED: bool = false;

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var found: texture_2d<f32>;

// Colors that are less apart are no step.
const LEAST: f32 = 0.07;
// How many pixels a step is followed to each side.
const LONGEST: i32 = 28;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Also beyond the border.
fn color(pixel: vec2i) -> vec4f {
    return textureLoad(picture, clamp(pixel, vec2i(0), vec2i(textureDimensions(picture)) - 1), 0);
}
fn apart(a: vec4f, b: vec4f) -> f32 {
    let d = abs(a - b);
    return max(max(d.r, d.g), max(d.b, d.a));
}

// A step on the left side of the pixel, and one on its upper side.
@fragment
fn steps(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let own = color(pixel);
    let left = color(pixel - vec2i(1, 0));
    let above = color(pixel - vec2i(0, 1));
    let here = vec2f(apart(own, left), apart(own, above));
    if all(here < vec2f(LEAST)) {
        return vec4f(0.0);
    }
    let right = color(pixel + vec2i(1, 0));
    let below = color(pixel + vec2i(0, 1));
    let left2 = color(pixel - vec2i(2, 0));
    let above2 = color(pixel - vec2i(0, 2));
    // Next to a step that is twice as high this one is a part of its slope.
    let beside = max(apart(own, right), apart(own, below));
    let behind = max(apart(left, left2), apart(above, above2));
    let most = max(max(here.x, here.y), max(beside, behind));
    var is_step = (here >= vec2f(LEAST)) & (2.0 * here >= vec2f(most));
    if SAMPLED {
        is_step &= vec2<bool>(is_sudden(left2, left, own, right), is_sudden(above2, above, own, below));
    }
    return vec4f(select(vec2f(0.0), vec2f(1.0), is_step), 0.0, 1.0);
}
// Whether the color changes from `b` to `c` and does not go on like that on either side.
fn is_sudden(a: vec4f, b: vec4f, c: vec4f, d: vec4f) -> bool {
    let step = c - b;
    return max(dot(step, b - a), dot(step, d - c)) < 0.3 * dot(step, step);
}

// Whether there is a step on the side `which` of a pixel: 0 for the left one, 1 for the upper one.
fn has(pixel: vec2i, which: u32) -> bool {
    return textureLoad(found, pixel, 0)[which] > 0.5;
}

// How far a step goes on in one direction, and where it turns there: 1 away from the pixel, -1 to its own side, 2 to
// both and 0 for neither. `first` is the pixel that has the corner on its left or upper side.
struct End {
    length: f32,
    turn: f32,
}
fn follow(pixel: vec2i, along: vec2i, across: vec2i, which: u32, forward: bool) -> End {
    let step = select(-along, along, forward);
    let corner = select(vec2i(0), along, forward);
    var at = pixel;
    var length = 0;
    while length < LONGEST {
        let away = has(at + corner + across, 1u - which);
        let own = has(at + corner, 1u - which);
        if away || own {
            return End(f32(length), select(select(-1.0, 1.0, away), 2.0, away && own));
        }
        if !has(at + step, which) {
            break;
        }
        at += step;
        length++;
    }
    return End(f32(length), 0.0);
}

// What the line from `a` to `b` cuts off from the pixel between `x` and `x + 1`: above the step, and below it.
fn cut_off(a: vec2f, b: vec2f, x: f32) -> vec2f {
    let begin = max(x, a.x);
    let end = min(x + 1.0, b.x);
    if begin >= end {
        return vec2f(0.0);
    }
    let slope = (b.y - a.y) / (b.x - a.x);
    let first = a.y + (begin - a.x) * slope;
    let last = a.y + (end - a.x) * slope;
    let width = end - begin;
    if first * last >= 0.0 {
        let area = 0.5 * (first + last) * width;
        return vec2f(max(area, 0.0), max(-area, 0.0));
    }
    let part = first / (first - last);
    let areas = 0.5 * width * vec2f(first * part, last * (1.0 - part));
    return vec2f(max(areas.x, areas.y), max(-areas.x, -areas.y));
}

// For the step on one side of a pixel: what the pixel beyond it takes from this one, and this one from it.
fn share(pixel: vec2i, along: vec2i, across: vec2i, which: u32) -> vec2f {
    let before = follow(pixel, along, across, which, false);
    let after = follow(pixel, along, across, which, true);
    var turns = vec2f(before.turn, after.turn);
    // A crossing belongs to the line that goes on through it.
    if turns.x == 2.0 {
        turns.x = select(-turns.y, 0.0, turns.y == 2.0);
    }
    if turns.y == 2.0 {
        turns.y = -turns.x;
    }
    let length = before.length + after.length + 1.0;
    let first = vec2f(0.0, 0.5 * turns.x);
    let last = vec2f(length, 0.5 * turns.y);
    if turns.x * turns.y < 0.0 {
        return cut_off(first, last, before.length);
    }
    let middle = vec2f(0.5 * length, 0.0);
    return cut_off(first, middle, before.length) + cut_off(middle, last, before.length);
}

@fragment
fn shares(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let own = textureLoad(found, pixel, 0).xy;
    var out = vec4f(0.0);
    if own.y > 0.5 {
        out = vec4f(share(pixel, vec2i(1, 0), vec2i(0, -1), 1u), out.zw);
    }
    if own.x > 0.5 {
        out = vec4f(out.xy, share(pixel, vec2i(0, 1), vec2i(-1, 0), 0u));
    }
    return out;
}

@fragment
fn mix_steps(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(at.xy);
    let own = textureLoad(found, pixel, 0);
    // From above, below, the left and the right.
    let parts = vec4f(own.y, textureLoad(found, pixel + vec2i(0, 1), 0).x, own.w,
                      textureLoad(found, pixel + vec2i(1, 0), 0).z);
    let center = color(pixel);
    let above = color(pixel - vec2i(0, 1));
    let below = color(pixel + vec2i(0, 1));
    let left = color(pixel - vec2i(1, 0));
    let right = color(pixel + vec2i(1, 0));
    if max(parts.x, parts.y) >= max(parts.z, parts.w) {
        return center + (above - center) * parts.x + (below - center) * parts.y;
    }
    return center + (left - center) * parts.z + (right - center) * parts.w;
}
