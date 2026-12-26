// Works out the light of the probes that `include/probes.wgsl` reads.
//
// `probes.rs` has drawn what each probe sees: what color it is, where it faces, how far away it is and what it shines
// by itself. So no surface is drawn twice, however many lamps there are. For each source of light alone these entry
// points find what the surfaces throw back at first, and then what they throw back of that.
#include "include/std.wgsl"
#include "include/probes.wgsl"

struct Job {
    // 0 for what shines by itself, 1 for the sky, 2 for the sun, 3 for a lamp and 4 for one side of a sky. `sort` begins
    // at this part of its grid.
    kind: u32,
    // Where its sums begin, from which row of `lamp_depths` its maps are, and how many texels a side of one has.
    first: u32,
    row: u32,
    texels: f32,
    // The light of the sky: how it changes along each axis, and in `w` in the middle. Or to which side it is.
    sky: vec4f,
    position: vec3f,
    inv_radius: f32,
    // To the sun, or where a lamp shines to.
    direction: vec3f,
    attenuation: f32,
    cone: f32,
    cone_attenuation: f32,
    // depth = x + y / distance, in the maps of a lamp.
    depth: vec2f,
    // From the world to a place in the map of the sun.
    to_map: mat4x4f,
}

struct Home {
    at: vec3f,
    // See `probes`.
    place: u32,
    // Where it is in `next`, and how many rows further the next color is.
    spot: vec3u,
    rows: u32,
}

@group(0) @binding(0) var<uniform> job: Job;
// Color, normal, own light and distance, see `surface_packed`.
@group(0) @binding(1) var seen: texture_2d<f32>;
@group(0) @binding(2) var lamp_depths: texture_depth_2d;
@group(0) @binding(3) var sun_depths: texture_depth_2d;
@group(0) @binding(4) var nearer: sampler_comparison;
@group(0) @binding(5) var linear_clamp: sampler;
@group(0) @binding(6) var<storage, read> homes: array<Home>;
@group(0) @binding(7) var<storage, read_write> sums: array<vec4f>;
// Turns into `probe_lights` for the next time that light is thrown.
@group(0) @binding(8) var next: texture_storage_3d<rgba16float, write>;
// Of `measure` two numbers with 16 bits in a word, and of `sort` a texel of `probe_parts`.
@group(0) @binding(9) var<storage, read_write> found: array<u32>;
@group(0) @binding(10) var nearest_clamp: sampler;

const SIDE: u32 = 16u;
const EACH: u32 = 1536u;
const GROUP: u32 = 64u;
var<workgroup> parts: array<ProbeLight, GROUP>;
var<workgroup> shares: array<f32, GROUP>;

// One direction from a probe, and what is there.
struct Ray {
    // The way to it, 1 long along the axis of its face.
    to: vec3f,
    // How much of all directions it stands for.
    share: f32,
    far: f32,
    word: vec4f,
}

fn towards(face: u32, at: vec2f) -> vec3f {
    switch face {
        case 0u: { return vec3f(1.0, -at.y, at.x); }
        case 1u: { return vec3f(-1.0, -at.y, -at.x); }
        case 2u: { return vec3f(at.x, 1.0, -at.y); }
        case 3u: { return vec3f(at.x, -1.0, at.y); }
        case 4u: { return vec3f(-at.x, -at.y, 1.0); }
        default: { return vec3f(at.x, -at.y, -1.0); }
    }
}
fn texel_of(number: u32, i: u32) -> vec2u {
    let columns = textureDimensions(seen).x / (SIDE * PROBE_FACES);
    let face = i / (SIDE * SIDE);
    return vec2u(((number % columns) * PROBE_FACES + face) * SIDE + i % SIDE,
                 (number / columns) * SIDE + (i / SIDE) % SIDE);
}
fn ray(number: u32, i: u32) -> Ray {
    let place = vec2u(i % SIDE, (i / SIDE) % SIDE);
    let to = towards(i / (SIDE * SIDE), vec2f(place) / (PROBE_SIDE - 1.0) * 2.0 - 1.0);
    // The outer texels lie on the edge, with one half beyond it.
    let edge = select(vec2f(1.0), vec2f(0.5), (place == vec2u(0u)) | (place == vec2u(SIDE - 1u)));
    let length = dot(to, to);
    let word = textureLoad(seen, texel_of(number, i), 0);
    return Ray(to, edge.x * edge.y / (length * sqrt(length)), abs(word.w), word);
}

// The color of a surface. The back of something solid has none, as a probe that sees it lies within that.
fn color_of(word: vec4f) -> vec3f {
    let bits = u32(word.x);
    let color = vec3f(vec3u(bits, bits >> 8u, bits >> 16u) & vec3u(255u)) / 255.0;
    return color * color;
}
fn normal_of(word: vec4f) -> vec3f {
    let bits = u32(word.y);
    let e = vec2f(vec2u(bits, bits >> 12u) & vec2u(4095u)) / 4095.0 * 2.0 - 1.0;
    let z = 1.0 - abs(e.x) - abs(e.y);
    let t = max(-z, 0.0);
    return normalize(vec3f(e.x - select(-t, t, e.x >= 0.0), e.y - select(-t, t, e.y >= 0.0), z));
}
fn glow_of(word: vec4f) -> vec3f {
    let bits = u32(word.z);
    return vec3f(vec3u(bits, bits >> 6u, bits >> 12u) & vec3u(63u)) * exp2(f32(bits >> 18u) - 32.0);
}

// The light of the sky from there. That of one side is the square, so that all six are the same from everywhere.
fn sky_from(to: vec3f) -> f32 {
    let light = max(dot(job.sky, vec4f(to, 1.0)), 0.0);
    return select(light, light * light, job.kind == 4u);
}
// How much of the light of this lamp or sun arrives at a point, as a white surface throws it back.
fn lit_by(point: vec3f, normal: vec3f) -> f32 {
    if job.kind == 2u {
        let slope = dot(normal, job.direction);
        if slope <= 0.0 {
            return 0.0;
        }
        // `texels` is how long one is here.
        let at = job.to_map * vec4f(point + normal * job.texels * 2.0, 1.0);
        return slope * textureSampleCompareLevel(sun_depths, nearer, at.xy, at.z + 0.00005);
    }
    let away = job.position - point;
    let distance = length(away);
    let to_light = away / max(distance, 1e-6);
    let slope = dot(normal, to_light);
    var near = distance * job.inv_radius;
    near *= near;
    near = max(1.0 - near * near, 0.0);
    if slope <= 0.0 || near <= 0.0 {
        return 0.0;
    }
    var strength = near * near * pow(max(distance, 0.0001), -job.attenuation);
    if job.cone > -1.5 {
        let inside = max(dot(-to_light, job.direction), job.cone);
        let rim = max(0.0001, (1.0 - inside) / (1.0 - job.cone));
        strength *= 1.0 - pow(rim, job.cone_attenuation);
    }
    if strength <= 0.0 {
        return 0.0;
    }
    // Lift it by a little more than a texel, but not through the next wall.
    let lifted = point + normal * min(3.0 / job.texels * distance, 0.5) - job.position;
    let through = probe_way(lifted);
    let low = floor(clamp((through.at * 0.5 + 0.5) * job.texels, vec2f(0.5), vec2f(job.texels - 1.0)) - 0.5);
    let corner = vec2f(f32(through.face) * job.texels, f32(job.row)) + low;
    // The surface goes on as a plane, so each of the four texels is compared with the depth that it has there. All have to
    // be open: far away a texel is wider than a wall is thick, and lies partly beside the house.
    for (var j = 0u; j < 4u; j++) {
        let beside = vec2f(vec2u(j & 1u, j >> 1u));
        let to = towards(through.face, (low + beside + 0.5) / job.texels * 2.0 - 1.0);
        // The depth has 16 bits.
        let own = job.depth.x + job.depth.y * dot(normal, to) / dot(normal, lifted) + 1.0 / 65535.0;
        if !(own > textureLoad(lamp_depths, vec2u(corner + beside), 0)) {
            return 0.0;
        }
    }
    return slope * strength;
}

fn add(sum: ptr<function, ProbeLight>, more: ProbeLight) {
    (*sum).r += more.r;
    (*sum).g += more.g;
    (*sum).b += more.b;
}
fn add_ray(sum: ptr<function, ProbeLight>, light: vec3f, to: vec3f, share: f32) {
    let way = vec4f(to, 1.0) * share;
    (*sum).r += light.r * way;
    (*sum).g += light.g * way;
    (*sum).b += light.b * way;
}

// What `ProbeLight` has for one color: from the average of the light times its direction and, in `w`, of the light alone.
// The square of that has the same average, and grows as much towards the light. If more than three quarters came from one
// side, the other one would be below 0, so that is the most.
fn root_of(light: vec4f) -> vec4f {
    let mean = max(light.w, 0.0);
    let size = length(light.xyz);
    let way = min(size, 0.75 * mean);
    let root = sqrt(0.5 * (mean + sqrt(max(mean * mean - 4.0 / 3.0 * way * way, 0.0))));
    return vec4f(light.xyz * (way / max(size * root, 1e-12)), root);
}

// Put together what the invocations of a group have found, and keep it.
fn finish(number: u32) {
    var sum = parts[0];
    var all = shares[0];
    for (var i = 1u; i < GROUP; i++) {
        add(&sum, parts[i]);
        all += shares[i];
    }
    let light = array(sum.r / all, sum.g / all, sum.b / all);
    let home = homes[number];
    for (var i = 0u; i < 3u; i++) {
        sums[job.first + number * 3u + i] += light[i];
        textureStore(next, home.spot + vec3u(0u, i * home.rows, 0u), root_of(light[i]));
    }
}
// The light outside of the grids, in the last row: that of the sky, if this is it. See `average_of` in `probes.rs`.
fn finish_outside(is_first: bool) {
    let row = textureDimensions(next).y - 1u;
    var light = vec4f(0.0);
    if is_first && job.kind == 1u {
        light = job.sky * vec4f(vec3f(1.0 / 3.0), 1.0);
    } else if is_first && job.kind == 4u {
        light = vec4f(job.sky.xyz / 8.0, 1.0 / 6.0);
    }
    for (var i = 0u; i < 3u; i++) {
        textureStore(next, vec3u(i, row, 0u), root_of(light));
    }
}
fn is_home(number: u32) -> bool {
    return (homes[number].place & 0xffu) != 0x80u;
}

// The light that comes to a probe straight from the source, or from what the source shines on.
@compute @workgroup_size(GROUP)
fn first(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) own: u32) {
    let number = group.x;
    var sum: ProbeLight;
    var all = 0.0;
    if is_home(number) {
        for (var i = own; i < EACH; i += GROUP) {
            let r = ray(number, i);
            let to = normalize(r.to);
            var light = vec3f(0.0);
            if r.far == 0.0 {
                if job.kind == 1u || job.kind == 4u {
                    light = vec3f(sky_from(to));
                }
            } else if r.word.w > 0.0 {
                if job.kind == 0u {
                    light = glow_of(r.word);
                } else if job.kind == 2u || job.kind == 3u {
                    light = color_of(r.word) * lit_by(homes[number].at + r.to * r.far, normal_of(r.word));
                }
            }
            add_ray(&sum, light, to, r.share);
            all += r.share;
        }
    }
    parts[own] = sum;
    shares[own] = max(all, 1e-9);
    workgroupBarrier();
    if own == 0u {
        finish(number);
        if number == 0u {
            finish_outside(true);
        }
    }
}

// What comes to a surface of the light that was thrown before.
fn thrown_on(point: vec3f, normal: vec3f, view: vec3f) -> vec3f {
    let sum = probe_light(point + normal * PROBE_LIFT + view * PROBE_PULL, normal, normal, false);
    // `probes.outside` is 0 here.
    let row = textureDimensions(probe_lights).y - 1u;
    let outside = ProbeLight(textureLoad(probe_lights, vec3u(0u, row, 0u), 0), textureLoad(probe_lights, vec3u(1u, row, 0u), 0),
                             textureLoad(probe_lights, vec3u(2u, row, 0u), 0));
    let root = sum.around + probe_root(outside, normal) * (1.0 - sum.sure);
    return root * root;
}

// What the surfaces throw back of the light that `probes` has.
@compute @workgroup_size(GROUP)
fn again(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) own: u32) {
    let number = group.x;
    var sum: ProbeLight;
    var all = 0.0;
    if is_home(number) {
        for (var i = own; i < EACH; i += GROUP) {
            let r = ray(number, i);
            var light = vec3f(0.0);
            if r.word.w > 0.0 {
                let normal = normal_of(r.word);
                light = color_of(r.word) * thrown_on(homes[number].at + r.to * r.far, normal, -normalize(r.to));
            }
            add_ray(&sum, light, normalize(r.to), r.share);
            all += r.share;
        }
    }
    parts[own] = sum;
    shares[own] = max(all, 1e-9);
    workgroupBarrier();
    if own == 0u {
        finish(number);
        if number == 0u {
            finish_outside(false);
        }
    }
}

// The distances for `probe_sees`, and in `sums` how much of what a probe sees is the back of something, and the way to
// the nearest such place. Or -1 and the way to a surface that it touches: it would look through what is nearer still.
const TOUCHES: f32 = 0.002;
var<workgroup> nearest: array<vec4f, GROUP>;
var<workgroup> touched: array<vec4f, GROUP>;
var<workgroup> backs: array<f32, GROUP>;
@compute @workgroup_size(GROUP)
fn measure(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) own: u32) {
    let number = group.x;
    var least = vec4f(0.0, 0.0, 0.0, 1e9);
    var front = vec4f(0.0, 0.0, 0.0, TOUCHES);
    var back = 0.0;
    var all = 0.0;
    // Two texels share a word, so one invocation has both.
    for (var i = own * 2u; i < EACH; i += GROUP * 2u) {
        var both = vec2f(0.0);
        for (var j = 0u; j < 2u; j++) {
            let r = ray(number, i + j);
            let near = select(0.0, 1.0 / max(r.far, 1e-4), r.far > 0.0);
            both = select(vec2f(both.x, near), vec2f(near, 0.0), j == 0u);
            let way = vec4f(r.to, length(r.to)) * r.far;
            if r.word.w < 0.0 {
                back += r.share;
                least = select(least, way, way.w < least.w);
            } else if r.far > 0.0 {
                front = select(front, way, way.w < front.w);
            }
            all += r.share;
        }
        let at = texel_of(number, i);
        found[(at.y * textureDimensions(seen).x + at.x) / 2u] = pack2x16float(both);
    }
    nearest[own] = least;
    touched[own] = front;
    backs[own] = back;
    shares[own] = all;
    workgroupBarrier();
    if own == 0u {
        for (var i = 1u; i < GROUP; i++) {
            least = select(least, nearest[i], nearest[i].w < least.w);
            front = select(front, touched[i], touched[i].w < front.w);
            back += backs[i];
            all += shares[i];
        }
        sums[number] = select(vec4f(least.xyz, back / all), vec4f(front.xyz, -1.0), front.w < TOUCHES);
    }
}

// Some of the parts of the grid `job.first`, as `probe_parts` has them. Their numbers begin at `job.row`.
@compute @workgroup_size(GROUP)
fn sort(@builtin(global_invocation_id) id: vec3u) {
    let grid = probes.all[job.first];
    let row = vec3u((grid.last + 1.0) * grid.parts);
    let own = job.kind + id.x;
    if own < row.x * row.y * row.z {
        let part = vec3u(own % row.x, own / row.x % row.y, own / (row.x * row.y));
        found[job.row + own] = pack4x8snorm(known_of(grid, vec3f(part)));
    }
}

// How many metres a point lies behind what a probe sees there, across that surface. `probe_sees` goes by what lies between
// four texels, which is too near where two walls meet. The surfaces themselves are known here, and each goes on beyond
// its texel: so a corner is where it is, and the edge of something in front only hides a little more.
fn behind(number: u32, at: vec3f) -> f32 {
    let home = probe_homes[number];
    let through = probe_way(at - home.xyz);
    let low = min(vec2u((through.at * 0.5 + 0.5) * (PROBE_SIDE - 1.0)), vec2u(SIDE - 2u));
    var most = select(1e9, -1e9, home.w > 0.0);
    for (var j = 0u; j < 4u; j++) {
        let place = low + vec2u(j & 1u, j >> 1u);
        let r = ray(number, (through.face * SIDE + place.y) * SIDE + place.x);
        if r.far > 0.0 {
            let normal = normal_of(r.word);
            most = max(most, dot(faceForward(normal, r.to, normal), home.xyz + r.to * r.far - at));
        }
    }
    return most;
}

// No wall between two rooms is thinner. What lies less far behind a surface is within the wall, and nobody asks there.
const THIN: f32 = 0.19;
// So far behind a surface a point still counts as one before it.
const NEAR: f32 = 0.02;
// And so far behind it lies within something solid.
const SOLID: f32 = 0.08;
// It goes by points that lie evenly in the part, also on its edges.
var<private> was_dead: array<bool, 125>;
fn known_of(grid: ProbeGrid, part: vec3f) -> vec4f {
    let last = grid.last;
    let middle = (part + 0.5) / grid.parts - 0.5;
    let low = clamp(floor(middle), vec3f(0.0), max(last - 1.0, vec3f(0.0)));
    // Beyond the outer probes there are none, and the next one stands for them.
    let least = select(vec3f(0.0), last, middle > last);
    let most = select(last, vec3f(0.0), middle < vec3f(0.0));
    var numbers: array<u32, 8>;
    for (var j = 0u; j < 8u; j++) {
        numbers[j] = probe_number(grid, clamp(probe_corner(j) + low, least, most));
    }
    // The points are nearer to each other than a surface is to the place where it asks for its light.
    let size = 1.0 / (grid.parts * grid.scale);
    let along = select(3u, 5u, max(size.x, max(size.y, size.z)) > 0.26);
    let points = along * along * along;
    var whole = 0xffu;
    var some = 0u;
    // From what is solid to where one sees.
    var open = vec3f(0.0);
    var is_deep = false;
    var is_beyond = false;
    // Who sees something by the surfaces, and who is in another room than some place here, or has something between.
    var near = 0u;
    var apart = 0u;
    // The same where a point is not far behind a surface.
    var close = 0u;
    var far_from = 0u;
    for (var i = 0u; i < points; i++) {
        let side = side_of(i, along);
        let place = middle + side * 0.5 / grid.parts;
        let at = (place - grid.shift) / grid.scale;
        // By the pictures of the probes, as a picture of the scene asks them, and by the surfaces themselves.
        var best = 0.0;
        var well = 0u;
        var any = 0u;
        var deep = 1e9;
        var exact = 0u;
        var hidden = 0u;
        var almost = 0u;
        for (var j = 0u; j < 8u; j++) {
            let sees = probe_sees(numbers[j], at);
            best = max(best, sees);
            // A little less than all is what a rounded surface does to the pictures of the probes.
            well |= u32(sees > 0.7) << j;
            any |= u32(sees > 0.0) << j;
            let own = select(behind(numbers[j], at), 0.0, sees >= 1.0);
            deep = min(deep, own);
            exact |= u32(own < NEAR) << j;
            hidden |= u32(own > THIN - NEAR) << j;
            almost |= u32(own < SOLID) << j;
        }
        // It lies within something solid, or in a room that none of these probes sees.
        was_dead[i] = deep > SOLID;
        if almost != 0u {
            close |= almost;
            far_from |= hidden;
        }
        if deep < NEAR {
            // Only if nobody seems to see it the surfaces decide, so that light has no steps.
            whole &= select(well, exact, any == 0u);
            some |= select(any, exact, any == 0u);
            near |= exact;
            apart |= hidden;
        }
        is_deep |= was_dead[i];
        is_beyond |= deep > THIN;
        open += select(side, -side, was_dead[i]);
    }
    if some == 0u {
        // Look around the cell. The one that sees most of the part counts alone, and of those the nearest. Another room
        // must not begin in the part, as nobody asks there.
        var next = vec3f(0.0);
        var most = 0.0;
        for (var j = 0u; j < 64u; j++) {
            let step = vec3f((vec3u(j) >> vec3u(0u, 2u, 4u)) & vec3u(3u)) - 1.0;
            let spot = floor(middle) + step;
            if any(spot < vec3f(0.0)) || any(spot > last) || all(abs(step - 0.5) < vec3f(1.0)) {
                continue;
            }
            let number = probe_number(grid, spot);
            var sees = 0.0;
            for (var i = 0u; i < points; i++) {
                let place = middle + side_of(i, along) * 0.5 / grid.parts;
                let own = behind(number, (place - grid.shift) / grid.scale);
                sees += select(f32(own < NEAR), -1e9, own > THIN);
            }
            let far = length((spot - middle) / grid.scale);
            if sees > 0.0 && sees + 1.0 / (1.0 + far) > most {
                most = sees + 1.0 / (1.0 + far);
                next = select(step, step - 1.0, step < vec3f(1.0));
            }
        }
        if most > 0.0 {
            return vec4f(next * 0.4, -126.0 / 127.0);
        }
        // Only the tip of a room can reach in here between the points, or the edge of a surface.
        let own = close & ~far_from;
        return asked(select(0u, 0xffu, own == 0u), select(own, 0xffu, own == 0u));
    }
    // The card mixes one probe, two beside each other, four of a side or all eight. For each axis it takes the lower side,
    // the upper one or both. Find out where most of the light would come from, if only those count that see all of it.
    // A surface in this part most likely faces to the open side.
    let normal = select(vec3f(0.0), open / max(length(open), 1e-6), is_deep);
    let ahead = probe_ahead(saturate(middle - low), normal);
    var taken = vec3f(0.0);
    var most_near = 0.0;
    var all_near = 0.0;
    for (var j = 0u; j < 8u; j++) {
        let share = select(1.0 - ahead, ahead, probe_corner(j) == vec3f(1.0));
        all_near += f32((some >> j) & 1u) * share.x * share.y * share.z;
    }
    for (var i = 0u; i < 27u; i++) {
        let sides = vec3u(i % 3u, i / 3u % 3u, i / 9u);
        let lower = sides != vec3u(2u);
        let upper = sides != vec3u(1u);
        var mask = 0u;
        for (var j = 0u; j < 8u; j++) {
            mask |= u32(all(select(lower, upper, probe_corner(j) == vec3f(1.0)))) << j;
        }
        let share = select(vec3f(0.0), 1.0 - ahead, lower) + select(vec3f(0.0), ahead, upper);
        let own = share.x * share.y * share.z;
        if (mask & ~(whole & some)) == 0u && own > most_near {
            most_near = own;
            taken = vec3f(upper) - vec3f(lower);
        }
    }
    // A plane between where one sees and where nobody does. If there is one, no probe has to be asked for that. It lies as
    // far behind the surface as it can, as a point that is asked for lies before it, and in a corner there is none.
    var front = 9.0;
    var back = -9.0;
    for (var i = 0u; i < points; i++) {
        let far = dot(side_of(i, along), normal);
        front = select(min(front, far), front, was_dead[i]);
        back = select(back, max(back, far), was_dead[i]);
    }
    let is_split = is_deep && front > back;
    // Where others see much of it too, the edge of what they see would have steps.
    if most_near < 0.95 * all_near || (is_beyond && !is_split) {
        if is_beyond {
            return asked(some, some);
        }
        let sure = near & ~apart & ~whole;
        return asked(some & ~sure, (some & ~whole) | sure);
    }
    // Beyond the outer probes a cell has only one side.
    taken = select(select(taken, vec3f(-1.0), middle > last), vec3f(1.0), middle < vec3f(0.0));
    let plane = select(-126.0 / 127.0, 0.9 * (back + 0.02) / PROBE_PLANE, is_split);
    return vec4f((taken * 2.0 + normal * 0.9) / 5.0, plane);
}
// From -1 to 1 along each axis of a part.
fn side_of(i: u32, along: u32) -> vec3f {
    return vec3f(vec3u(i % along, i / along % along, i / (along * along))) / f32(along - 1u) * 2.0 - 1.0;
}
// For a part where the probes have to be asked: see `probe_parts`.
fn asked(some: u32, not_all: u32) -> vec4f {
    let bits = some | (not_all << 8u);
    return vec4f(vec3f(vec3u(bits & 63u, (bits >> 6u) & 31u, bits >> 11u)) / 127.0, -1.0);
}
