// A lens that is sharp at one distance. What is nearer or further away gets blurred, every point into a disc of light.
//
// The picture is taken apart at half the size: what is behind that distance, and what is before it. `fs_blur` blurs both
// and `fs_join` lays them over the sharp picture. So something before the focus spreads over what is behind it, also
// beyond its own outline, and nothing behind the focus gets over something sharp. All sizes are radii of discs in pixels
// of half the size.
//
// Whoever includes it has the `depths` of the scene, and `samples()` and `depth_at()` for them.
#include "range.wgsl"

struct Focus {
    // The size is x + y * depth: above 0 behind the focus, below 0 before it.
    lens: vec2f,
    // No disc is larger.
    limit: f32,
    // 0 when there is nothing that one can see through, and then nobody has written `veils`.
    veiled: f32,
}
@group(0) @binding(0) var<uniform> focus: Focus;
@group(0) @binding(1) var smooth_clamp: sampler;
// The sharp picture, and for `fs_join` what of it is behind the focus.
@group(0) @binding(3) var picture: texture_2d<f32>;
// What is behind the focus: light times how much it counts, and that, see `weight_of`. What is before it: light times its
// part of the pixel, and that part.
@group(0) @binding(4) var far: texture_2d<f32>;
@group(0) @binding(5) var near: texture_2d<f32>;
// The size of what is before the focus times its part. Then above 0 where not all of the pixel is equally far away.
@group(0) @binding(6) var near_sizes: texture_2d<f32>;
// The largest disc of something near that gets here.
@group(0) @binding(7) var reach: texture_2d<f32>;
// The depth of what one can see through times how much of a pixel it covers, and that.
@group(0) @binding(8) var veils: texture_2d<f32>;

// Of `reach`.
const TILE: i32 = 16;
// With their middle these are 37 looks, all equally far from each other.
const RINGS: f32 = 3.0;
// What is sharp counts this much among what is behind the focus: enough to be there where nothing else is.
const FAINT: f32 = 0.0003;
// And this much where something sharp that one can see through ends, for it has two colors.
const FAINTER: f32 = 0.00002;
// Of a light above this less and less spreads, or a glint of one pixel would be a white disc for one picture.
const LIMIT: f32 = 32.0;

@vertex
fn vs(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    return vec4f(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn size_of(depth: f32) -> f32 {
    return clamp(focus.lens.x + focus.lens.y * depth, -focus.limit, focus.limit);
}
// From sharp to blurred. In between the sharp picture and the blurred one share a pixel.
fn soft(size: f32) -> f32 {
    return smoothstep(0.25, 1.0, size);
}

// Pixels of a smaller level mix what is hardly blurred with what is behind it. The light of the first must not get far, so
// it counts less, as its disc is smaller. So this tells the size too.
fn weight_of(size: f32) -> f32 {
    let part = size / focus.limit;
    return 64.0 * part * part;
}
fn size_by(weight: f32) -> f32 {
    return focus.limit * 0.125 * sqrt(weight);
}

// What there is at one sample.
struct Point {
    // The size of what is behind the focus. Below 0 there is only something before it.
    behind: f32,
    // The part that is before it and blurred, and the size of that.
    before: f32,
    before_size: f32,
    // The part that is blurred, whatever it is.
    blurred: f32,
}
// Fire, smoke and glass have no depth of their own. A pixel has the one of what it mostly shows: a flame its own, and a
// clear pane that of what is behind it.
fn point_at(at: vec2i, i: u32, veil: vec2f) -> Point {
    let depth = depth_at(at, i);
    let solid = size_of(depth);
    if veil.y <= 0.2 {
        return Point(solid, soft(-solid), -solid, soft(abs(solid)));
    }
    let own = size_of(veil.x / veil.y);
    let part = select(smoothstep(0.2, 0.6, veil.y), 0.0, veil.x <= depth * veil.y);
    let both = vec2f(1.0 - part, part) * vec2f(soft(-solid), soft(-own));
    let before = both.x + both.y;
    return Point(
        select(mix(solid, own, part), solid, own < 0.0),
        before,
        -dot(both, vec2f(solid, own)) / max(before, 1e-4),
        mix(soft(abs(solid)), soft(abs(own)), part),
    );
}

// In the range of the display a light is only as bright as paper. So there what is almost white counts as a lamp.
const LAMP: f32 = 0.9;
fn light_of(held: vec3f) -> vec3f {
    if SCENE_LIGHT {
        let light = clamp(held, vec3f(0.0), vec3f(MOST_LIGHT));
        let peak = max(max(light.r, light.g), light.b);
        if peak > LIMIT {
            return light * (LIMIT * (1.0 + log(peak / LIMIT)) / peak);
        }
        return light;
    }
    let light = srgb_to_linear(held);
    return light / (1.0 - LAMP * max(max(light.r, light.g), light.b));
}
fn held_of(light: vec3f) -> vec3f {
    if SCENE_LIGHT {
        // The format of the scene has few steps and takes the one below. So what did not change has to be a little above.
        return light * 1.002;
    }
    return linear_to_srgb(light / (1.0 + LAMP * max(max(light.r, light.g), light.b)));
}

// For what blends to be hidden behind what is solid. Of four pixels the furthest, and `point_at` looks once more.
@fragment
fn fs_solid(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
    let place = vec2i(at.xy) * 2;
    let last = vec2i(textureDimensions(depths)) - 1;
    var depth = 1.0;
    for (var i = 0; i < 4; i++) {
        depth = min(depth, depth_at(min(place + vec2i(i & 1, i >> 1), last), 0u));
    }
    return depth;
}

struct Layers {
    @location(0) far: vec4f,
    @location(1) near: vec4f,
    @location(2) near_size: vec2f,
}

@fragment
fn fs_split(@builtin(position) at: vec4f) -> Layers {
    let last = vec2i(textureDimensions(picture)) - 1;
    let count = samples();
    var all = Layers();
    var veil = vec2f(0.0);
    var outline = 0.0;
    var flame = 0.0;
    if focus.veiled > 0.0 {
        let whole = vec2f(textureDimensions(veils));
        veil = textureLoad(veils, min(vec2i(at.xy), vec2i(whole) - 1), 0).xy;
        // The outline of a flame goes through pixels of this size. So what is beside one may have its light too, and must not
        // spread it when the flame is sharp.
        var most = veil;
        var little = veil.y;
        for (var i = 0; i < 4; i++) {
            let one = textureSampleLevel(veils, smooth_clamp, (at.xy + vec2f(vec2i(i & 1, i >> 1)) - 0.5) / whole, 0.0).xy;
            most = select(most, one, one.y > most.y);
            little = min(little, one.y);
        }
        outline = smoothstep(0.05, 0.2, most.y - little);
        let part = smoothstep(0.2, 0.6, veil.y);
        all.near_size.y = outline + part * (1.0 - part);
        flame = max(size_of(most.x / max(most.y, 1e-4)), 0.0);
    }
    var closest = focus.limit;
    var furthest = -focus.limit;
    var least = 64.0;
    var most = 0.0;
    for (var i = 0; i < 4; i++) {
        let corner = vec2i(i & 1, i >> 1);
        let place = min(vec2i(at.xy) * 2 + corner, last);
        let light = light_of(textureLoad(picture, place, 0).rgb);
        // The brighter the less, or a lamp that is sharp would light up what is blurred beside it.
        let bright = max(1.0 / (1.0 + max(max(light.r, light.g), light.b)), 0.1);
        // Of the samples of a pixel the two that are furthest out. So no outline gets into these four pixels unseen.
        var behind = 64.0;
        var before = vec2f(0.0);
        for (var s = 0; s < 2; s++) {
            let which = select(select(0u, 3u, corner.y == 1), select(2u, 1u, corner.x == 1), s == 1);
            let point = point_at(place, min(which, count - 1u), veil);
            closest = min(closest, point.behind);
            furthest = max(furthest, point.behind);
            before += 0.5 * point.before * vec2f(1.0, point.before_size);
            let its = point.behind * (1.0 - outline * saturate(1.0 - flame / max(point.behind, 1e-4)));
            let counts = select(weight_of(its), select(FAINT * bright, FAINTER, outline > 0.5), its < 0.25);
            least = min(least, counts);
            most = max(most, counts);
            behind = min(behind, counts * (1.0 - point.before));
        }
        all.far += 0.25 * vec4f(light, 1.0) * behind;
        all.near += 0.25 * vec4f(light, 1.0) * before.x;
        all.near_size += vec2f(0.25 * before.y, before.x);
    }
    // An outline has two colors in one pixel, and neither is of use.
    if most > FAINT && most > 8.0 * least {
        all.far = vec4f(0.0);
    }
    all.near_size.y += max(furthest - 1.2 * max(closest, 0.0) - 0.1, 0.0);
    return all;
}

// The next level: the mean of four pixels.
@fragment
fn fs_smaller(@builtin(position) at: vec4f) -> Layers {
    let place = at.xy * 2.0 / vec2f(textureDimensions(far));
    return Layers(
        textureSampleLevel(far, smooth_clamp, place, 0.0),
        textureSampleLevel(near, smooth_clamp, place, 0.0),
        textureSampleLevel(near_sizes, smooth_clamp, place, 0.0).xy,
    );
}

// `near` and `near_sizes` begin with their third level here.
@fragment
fn fs_tiles(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let texel = 1.0 / vec2f(textureDimensions(near));
    var most = 0.0;
    for (var i = 0; i < 4; i++) {
        let place = ((floor(at.xy) * 2.0 + vec2f(vec2i(i & 1, i >> 1))) * 2.0 + 1.0) * texel;
        let part = textureGather(3, near, smooth_clamp, place);
        let size = textureGather(0, near_sizes, smooth_clamp, place) / max(part, vec4f(1e-4));
        most = max(most, max(max(size.x, size.y), max(size.z, size.w)));
    }
    return vec4f(most);
}

// The largest disc that touches this tile or one beside it, for `fs_blur` looks between the tiles.
@fragment
fn fs_carry(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(reach)) - 1;
    let far_off = i32(focus.limit / f32(TILE)) + 2;
    var most = 0.0;
    for (var y = -far_off; y <= far_off; y++) {
        for (var x = -far_off; x <= far_off; x++) {
            let size = textureLoad(reach, clamp(vec2i(at.xy) + vec2i(x, y), vec2i(0), last), 0).x;
            let between = f32(TILE) * length(vec2f(max(abs(vec2i(x, y)) - 2, vec2i(0))));
            most = select(most, max(most, size), size > between);
        }
    }
    return vec4f(most);
}

// Added to a size where not all of the pixel is equally far away, or something near lies over it.
const MIXED: f32 = 128.0;
struct Blurred {
    // With its size, or -1 where nothing of it could be seen and this is a guess.
    @location(0) far: vec4f,
    // Light times what it covers, and that.
    @location(1) near: vec4f,
}

// How the looks into a disc are laid out: a middle and rings of 6, 12 and 18, with as much room for each.
struct Looks {
    rings: f32,
    // From ring to ring, in pixels.
    step: f32,
    // The level whose pixels are as large as that.
    level: f32,
    // One by the size of these pixels.
    fine: f32,
    // The part of the disc that one look stands for, as the square of a radius.
    share: f32,
}
fn looks(size: f32) -> Looks {
    let rings = clamp(ceil(size * 0.5 - 0.5), 1.0, RINGS);
    let step = size / (rings + 0.5);
    return Looks(rings, step, log2(max(step, 1.0)), 1.0 / max(step, 1.0), size * size / (1.0 + 3.0 * rings * (rings + 1.0)));
}
// From one look to the next in a ring, as a cosine and a sine.
const TURNS = array(vec2f(1.0, 0.0), vec2f(0.5, 0.8660254), vec2f(0.8660254, 0.5), vec2f(0.9396926, 0.3420201));
fn turned(way: vec2f, by: vec2f) -> vec2f {
    return vec2f(way.x * by.x - way.y * by.y, way.x * by.y + way.y * by.x);
}

// What is hidden here, by something near or because it is an outline: what is beside it.
fn guess(at: vec2f, own: vec4f, nearest: f32) -> vec3f {
    let texel = 1.0 / vec2f(textureDimensions(far));
    var beside = 0.0;
    var way = vec2f(2.0, 0.0);
    for (var i = 0; i < 6; i++) {
        beside = max(beside, textureSampleLevel(far, smooth_clamp, (at + way) * texel, 1.0).a);
        way = turned(way, TURNS[1]);
    }
    // Far enough to get over an outline.
    let l = looks(max(max(nearest, size_by(beside)), 3.0));
    // With a little of its own, so that there is something in any case.
    var sum = own * 1e-3;
    for (var ring = 1; ring <= i32(l.rings); ring++) {
        way = vec2f(f32(ring) * l.step, 0.0);
        for (var i = 0; i < 6 * ring; i++) {
            sum += textureSampleLevel(far, smooth_clamp, (at + way) * texel, l.level) / f32(ring * ring);
            way = turned(way, TURNS[ring]);
        }
    }
    return sum.rgb / max(sum.a, 1e-8);
}

// All that has a disc which gets here, for something behind the focus with a disc of this size.
fn gathered(at: vec2f, own: vec3f, size: f32) -> vec3f {
    let texel = 1.0 / vec2f(textureDimensions(far));
    let l = looks(size);
    let own_part = 1.0 / (size * size);
    let most_part = 1.0 / (l.step * l.step);
    // See `size_by`.
    let scale = focus.limit * 0.125;
    // What is as far away as this pixel. What is much nearer lies over it, and what is much further away shows beside its
    // outline.
    var same = vec4f(own, 1.0) * 1e-4;
    var over = vec4f(0.0);
    var under = vec4f(0.0);
    var open = 0.0;
    for (var ring = 0; ring <= i32(l.rings); ring++) {
        var way = vec2f(f32(ring) * l.step, 0.0);
        for (var i = 0; i < max(6 * ring, 1); i++) {
            let light = textureSampleLevel(far, smooth_clamp, (at + way) * texel, l.level);
            way = turned(way, TURNS[ring]);
            let root = inverseSqrt(max(light.a, 1e-6));
            let color = light.rgb * root * root;
            let its = scale * light.a * root;
            // What is less blurred does not get here from so far, and is brighter where it does.
            let gets_here = saturate((its - f32(ring) * l.step) * l.fine + 0.5);
            let part = gets_here * l.share * clamp(root * root / (scale * scale), own_part, most_part);
            let is_over = saturate(1.5 * size / scale * root - 2.0);
            let is_under = saturate(1.5 / size * its - 2.0);
            same += vec4f(color, 1.0) * (part * (1.0 - is_over - is_under));
            over += vec4f(color, 1.0) * (part * is_over);
            // Only a small part of its disc is looked at, and a lamp in there would be far too bright.
            let faint = is_under * gets_here / (1.0 + max(max(color.r, color.g), color.b));
            under += vec4f(color, 1.0) * faint;
            open += is_under * gets_here;
        }
    }
    open *= l.share * own_part;
    // A disc of few pixels hides what is behind it, or something thin would vanish.
    let seen = open / (open + same.a) * saturate(size * 0.5 - 1.0);
    let light = mix(same.rgb / same.a, under.rgb / max(under.a, 1e-6), seen);
    return mix(light, over.rgb / max(over.a, 1e-6), min(over.a, 1.0));
}

// What is before the focus: light times what it covers, and that. `nearest` is the size of the largest disc.
fn before_focus(at: vec2f, nearest: f32) -> vec4f {
    let texel = 1.0 / vec2f(textureDimensions(near));
    let l = looks(nearest);
    var sum = vec4f(0.0);
    // What is near too, and does not get here.
    var beside = vec4f(0.0);
    var open = 1e-4;
    for (var ring = 0; ring <= i32(l.rings); ring++) {
        var way = vec2f(f32(ring) * l.step, 0.0);
        for (var i = 0; i < max(6 * ring, 1); i++) {
            let light = textureSampleLevel(near, smooth_clamp, (at + way) * texel, l.level);
            let its = textureSampleLevel(near_sizes, smooth_clamp, (at + way) * texel, l.level).x / max(light.a, 1e-4);
            way = turned(way, TURNS[ring]);
            let gets_here = saturate((its - f32(ring) * l.step) * l.fine + 0.5);
            sum += light * (gets_here * l.share / max(its * its, l.share));
            beside += light * (1.0 - gets_here);
            open += 1.0 - light.a;
        }
    }
    sum /= max(sum.a, 1.0);
    // Behind something near is what is beside it, and that may be near too.
    let hides = textureLoad(near, vec2i(at), 0).a * (1.0 - sum.a);
    return sum + beside * hides / (beside.a + open);
}

@fragment
fn fs_blur(@builtin(position) at: vec4f) -> Blurred {
    var out = Blurred();
    let nearest = textureSampleLevel(reach, smooth_clamp, at.xy / f32(TILE) / vec2f(textureDimensions(reach)), 0.0).x;
    if nearest > 0.25 {
        out.near = before_focus(at.xy, nearest);
        if out.near.a > 0.998 {
            // Nobody sees what is behind it.
            out.far = vec4f(out.near.rgb / out.near.a, -1.0);
            return out;
        }
    }
    let own = textureLoad(far, vec2i(at.xy), 0);
    if own.a < 1.2 * FAINTER {
        out.far = vec4f(guess(at.xy, own, nearest), -1.0);
    } else {
        let size = size_by(own.a);
        out.far = vec4f(own.rgb / own.a, size);
        // A smaller disc is not larger than a pixel here.
        if size > 1.0 {
            out.far = vec4f(mix(out.far.rgb, gathered(at.xy, out.far.rgb, size), saturate(size - 1.0)), size);
        }
        if out.near.a > 0.0 || textureLoad(near_sizes, vec2i(at.xy), 0).y > 0.0 {
            out.far.a += MIXED;
        }
    }
    return out;
}

// Over the sharp picture, by what the alpha says.
@fragment
fn fs_join(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let whole = vec2f(textureDimensions(far));
    let middle = at.xy * 0.5 / whole;
    // Most pixels are not at an outline, and need nothing but this.
    let around = textureGather(3, far, smooth_clamp, middle);
    let high = max(max(around.x, around.y), max(around.z, around.w));
    let low = min(min(around.x, around.y), min(around.z, around.w));
    if high < MIXED && low >= 0.0 {
        if high <= 0.25 {
            discard;
        }
        if low >= 1.0 && high < 1.2 * low {
            return vec4f(held_of(textureSampleLevel(far, smooth_clamp, middle, 0.0).rgb), 1.0);
        }
    }
    let before = textureSampleLevel(near, smooth_clamp, middle, 0.0);
    if before.a > 0.998 {
        return vec4f(held_of(before.rgb / before.a), 1.0);
    }
    return outline_at(at.xy, before);
}
// Where something sharp and something blurred meet.
fn outline_at(at: vec2f, before: vec4f) -> vec4f {
    let place = vec2i(at);
    let count = samples();
    // Of the four pixels around it the one with the most of a flame, whose outline would be blurred else.
    var veil = vec2f(0.0);
    if focus.veiled > 0.0 {
        let around = at * 0.5 / vec2f(textureDimensions(veils));
        let all = array(textureGather(0, veils, smooth_clamp, around), textureGather(1, veils, smooth_clamp, around));
        for (var i = 0; i < 4; i++) {
            veil = select(veil, vec2f(all[0][i], all[1][i]), all[1][i] > veil.y);
        }
    }
    // What is blurred most in this pixel, and the part of the pixel that is.
    var size = -1.0;
    var blurred = 0.0;
    var least = 1.0;
    for (var s = 0u; s < count; s++) {
        let point = point_at(place, s, veil);
        size = max(size, point.behind);
        blurred += point.blurred / f32(count);
        least = min(least, point.blurred);
    }
    let whole = vec2f(textureDimensions(far));
    if blurred == 0.0 && before.a == 0.0 {
        discard;
    }
    // Of the four pixels around it those that are blurred as much, or an outline would have stairs and a rim.
    let wide = max(size, 0.0);
    let between = at * 0.5 - 0.5;
    let part = fract(between);
    var sum = vec4f(0.0);
    for (var i = 0; i < 4; i++) {
        let corner = vec2i(i & 1, i >> 1);
        let one = textureLoad(far, clamp(vec2i(floor(between)) + corner, vec2i(0), vec2i(whole) - 1), 0);
        let its = select(one.a, one.a - MIXED, one.a >= MIXED);
        let side = select(1.0 - part, part, corner == vec2i(1));
        // What is sharp has no part in it. A guess is better than that, and what was seen is better than a guess.
        let like = select((min(its, wide) + 0.05) / (max(its, wide) + 0.05), select(0.3, 1.0, size < 0.0), its < 0.0);
        sum += vec4f(one.rgb, 1.0) * (side.x * side.y + 1e-3) * like * like * like * like;
    }
    let light = held_of(sum.rgb / sum.a);
    var behind = vec4f(light, 1.0) * blurred;
    let is_outline = saturate(soft(size) - least);
    if is_outline > 0.0 {
        // The color of something sharp and of what is blurred behind it are mixed here already. Only the second one may
        // change, or hair would vanish. So what it was goes and what it is comes.
        let known = textureSampleLevel(picture, smooth_clamp, at * 0.5 / whole, 0.0)
            + textureSampleLevel(picture, smooth_clamp, at * 0.5 / whole, 1.0) * 1e-2;
        let sharp = held_of(known.rgb / max(known.a, 1e-7));
        // As if the sharp thing was as bright as what is behind it. Nobody knows, and so it cannot be far off.
        let mixed = max(mix(light, sharp, blurred), vec3f(1e-4));
        let less = max(blurred * (sharp - light) / mixed, vec3f(0.0));
        let gone = max(max(less.r, less.g), less.b);
        behind = mix(behind, vec4f(gone * mixed + blurred * (light - sharp), gone), is_outline);
    }
    let over = held_of(before.rgb / max(before.a, 1e-4)) * before.a;
    return vec4f(behind.rgb * (1.0 - before.a) + over, 1.0 - (1.0 - behind.a) * (1.0 - before.a));
}
