//! pass=compute
// Fills the grid of `include/air.wgsl`: `light` works out what each cell of the air throws to the eye, and `gather` adds
// that up from the eye into the picture.
//
// Nothing is kept from the last picture, so each one has to be calm by itself. A cell looks at TAPS places along its
// slice. They differ within each block of 2 x 2 cells, and `gather` blurs over such blocks, so each place of the result
// has at least four times as many looks at different depths, and nothing is left of the pattern.
#include "include/air.wgsl"
#include "include/reach.wgsl"

const TAPS: u32 = 4u;
// Lamps cost most. Only so many of the taps look at them.
const LAMP_TAPS: u32 = 2u;
const MOST_CLOUDS: u32 = 64u;

struct Cloud {
    // Rows of the transform from the space of the camera to a cube from -1 to 1.
    to_own: array<vec4f, 3>,
    color: vec3f,
    density: f32,
    // In view space, with its radius.
    ball: vec4f,
    // Which part of the way from the middle to the side is its soft edge.
    edge: f32,
    // 1 for a ball and 0 for a box.
    round: f32,
}
struct Room {
    // How many there are. Without a grid of lamps that is up to 32.
    lamps: u32,
    clouds: u32,
    // 0 leaves all of it out, to find out what it costs.
    amount: f32,
    lamp_strength: f32,
    list: array<Cloud, MOST_CLOUDS>,
}
@group(1) @binding(0) var<uniform> room: Room;
@group(1) @binding(1) var made: texture_storage_3d<rgba16float, write>;
@group(1) @binding(2) var cells: texture_3d<f32>;

// A point in view space, from its place in the picture (0 to 1, down) and its depth.
fn point_at(picture: vec2f, depth: f32) -> vec3f {
    let c = frame.clip;
    let at = picture * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let flat = at * (c[3].w - c[2].w * depth) + c[2].xy * depth - c[3].xy;
    return vec3f(flat / vec2f(c[0].x, c[1].y), -depth);
}

// One bit for each cloud that reaches a block of cells, and for each lamp, which only counts without a grid of lamps.
var<workgroup> near_clouds: array<u32, 2>;
var<workgroup> near_lamps: u32;

fn find_near(first: vec3u, size: vec3u) {
    let low = vec3f(first) / vec3f(size);
    let high = vec3f(min(first + 4u, size)) / vec3f(size);
    let depth = vec2f(air_depth(low.z), air_depth(high.z));
    let middle = 0.5 * (point_at(0.5 * (low.xy + high.xy), depth.x) + point_at(0.5 * (low.xy + high.xy), depth.y));
    var radius = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let side = vec3u(i & 1u, (i >> 1u) & 1u, i >> 2u) == vec3u(1u);
        radius = max(radius, distance(middle, point_at(select(low.xy, high.xy, side.xy), select(depth.x, depth.y, side.z))));
    }
    var clouds = array<u32, 2>(0u, 0u);
    for (var i = 0u; i < room.clouds; i++) {
        let ball = room.list[i].ball;
        clouds[i >> 5u] |= select(0u, 1u << (i & 31u), distance(middle, ball.xyz) < radius + ball.w);
    }
    near_clouds = clouds;
    var lamps = 0u;
    for (var i = 0u; i < min(room.lamps, 32u); i++) {
        let away = distance(middle, lights[i].position) - radius;
        lamps |= select(0u, 1u << i, away * lights[i].inv_radius < 1.0);
    }
    near_lamps = lamps;
}

// What the air at a point throws back of white light, and what it takes away, both per metre.
fn thickness(point: vec3f, clouds: array<u32, 2>) -> vec4f {
    var sum = vec4f(frame.air.color, 1.0) * frame.air.density * air_thinner(air_height(point));
    for (var word = 0u; word < 2u; word++) {
        var left = clouds[word];
        while left != 0u {
            let cloud = room.list[32u * word + firstTrailingBit(left)];
            left &= left - 1u;
            let here = vec4f(point, 1.0);
            let own = vec3f(dot(cloud.to_own[0], here), dot(cloud.to_own[1], here), dot(cloud.to_own[2], here));
            let soft = 1.0 - smoothstep(vec4f(1.0 - cloud.edge), vec4f(1.0), vec4f(abs(own), length(own)));
            let inside = select(soft.x * soft.y * soft.z, soft.w, cloud.round > 0.0);
            sum += vec4f(cloud.color, 1.0) * (cloud.density * inside);
        }
    }
    return sum;
}

// Nearer to a lamp than `size` its light does not grow. A cell could not show that, and it would flicker.
fn lamp_in_air(index: u32, point: vec3f, way: vec3f, size: f32) -> vec3f {
    let light = lights[index];
    let ray = light.position - point;
    let distance = length(ray);
    var near = distance * light.inv_radius;
    near *= near;
    near = max(1.0 - near * near, 0.0);
    if near <= 0.0 {
        return vec3f(0.0);
    }
    let to_light = ray / max(distance, 1e-4);
    var strength = near * near * pow(max(distance, size), -light.attenuation);
    if light.cone > -1.5 {
        let inside = max(dot(-to_light, light.direction), light.cone);
        let rim = max(0.0001, (1.0 - inside) / (1.0 - light.cone));
        strength *= 1.0 - pow(rim, light.cone_attenuation);
    }
    if strength <= 0.0 {
        return vec3f(0.0);
    }
    if light.casts_shadow > 0.0 {
        let at = frame.spot_clip * vec4f(point, 1.0);
        let uv = at.xy / at.w * vec2f(0.5, -0.5) + 0.5;
        strength *= textureSampleCompareLevel(spot_depth, shadow_compare, uv, at.z / at.w + 0.00005);
        if SMOKE {
            strength *= spot_through(at, light.inv_radius);
        }
    } else if frame.lamp_grid.w != 0u {
        strength *= lamp_reaches(index, point, 0.0);
    }
    return light.color * (strength * air_phase(dot(way, to_light)));
}

// All of them. `near` has a bit for each one that may reach the point, if there is no grid of lamps.
fn lamps_in_air(point: vec3f, way: vec3f, rows: u32, near: u32) -> vec3f {
    let wide = 2.0 * (frame.clip[3].w - frame.clip[2].w * -point.z) / (frame.clip[1].y * f32(rows));
    let size = max(wide, 0.25);
    var sum = vec3f(0.0);
    if frame.lamp_grid.w != 0u {
        let list = lamp_cell(point);
        for (var i = list.x; i < list.y; i++) {
            sum += lamp_in_air((lamp_cells[i >> 1u] >> (16u * (i & 1u))) & 0xffffu, point, way, size);
        }
        return sum;
    }
    var left = near;
    while left != 0u {
        sum += lamp_in_air(firstTrailingBit(left), point, way, size);
        left &= left - 1u;
    }
    return sum;
}

@compute @workgroup_size(4, 4, 4)
fn light(
    @builtin(global_invocation_id) cell: vec3u,
    @builtin(workgroup_id) block: vec3u,
    @builtin(local_invocation_index) index: u32,
) {
    let size = textureDimensions(made);
    if index == 0u && (room.clouds > 0u || (room.lamps > 0u && frame.lamp_grid.w == 0u)) {
        find_near(block * 4u, size);
    }
    workgroupBarrier();
    if any(cell >= size) {
        return;
    }
    let clouds = near_clouds;
    let lamps = near_lamps;
    // Which of the four cells of its block this one is, in another order in the next slice.
    let turn = ((cell.x & 1u) * 2u + ((cell.x ^ cell.y) & 1u) + cell.z * 3u) & 3u;
    // Evenly spread over the cell, see "The Unreasonable Effectiveness of Quasirandom Sequences" (Roberts, 2018).
    let spread = vec2f(0.7548776662, 0.5698402910);
    let middle = point_at((vec2f(cell.xy) + 0.5) / vec2f(size.xy), air_depth((f32(cell.z) + 0.5) / f32(size.z)));
    let way = select(normalize(middle), vec3f(0.0, 0.0, -1.0), frame.clip[2].w == 0.0);
    let sunny = frame.air.sun * air_phase(dot(way, frame.air.sun_way));
    let has_sun = any(sunny > vec3f(0.0));
    var sum = vec4f(0.0);
    for (var tap = 0u; tap < TAPS; tap++) {
        // All places of a block in the order of their depth. Those for the lamps are every second one, and all cells look
        // at them at the same time, because cells wait for each other.
        let lit = tap < LAMP_TAPS;
        let number = f32(2u * (4u * (tap % LAMP_TAPS) + turn) + u32(!lit));
        let along = (f32(cell.z) + (number + 0.5) / f32(TAPS * 4u)) / f32(size.z);
        let across = fract(0.5 + (number + f32(cell.z)) * spread);
        let point = point_at((vec2f(cell.xy) + across) / vec2f(size.xy), air_depth(along));
        let thick = thickness(point, clouds);
        if thick.a <= 0.0 {
            continue;
        }
        var light = frame.ambient;
        if has_sun {
            light += sunny * sun_reaches(point, 0.0);
        }
        if lit {
            light += lamps_in_air(point, way, size.y, lamps) * (room.lamp_strength * f32(TAPS / LAMP_TAPS));
        }
        sum += vec4f(thick.rgb * light, thick.a);
    }
    textureStore(made, cell, sum / f32(TAPS));
}

// One column of the result, which stands on a corner between four cells.
@compute @workgroup_size(8, 8)
fn gather(@builtin(global_invocation_id) corner: vec3u) {
    let size = vec3f(textureDimensions(cells));
    let count = textureDimensions(cells).z;
    if any(corner.xy >= textureDimensions(made).xy) {
        return;
    }
    let picture = vec2f(corner.xy) / size.xy;
    // Four looks between the cells are a spline over 4 x 4 of them with the weights 1, 3, 3 and 1. An edge between light
    // and shadow has no steps then, and the pattern of 2 x 2 cells is gone.
    let low = (vec2f(corner.xy) - 0.75) / size.xy;
    let high = (vec2f(corner.xy) + 0.75) / size.xy;
    // Metres of the way for each metre of depth.
    let slant = distance(point_at(picture, 1.0), point_at(picture, 0.0));
    var light = vec3f(0.0);
    var covered = 0.0;
    var left = 1.0;
    var thick = 0.0;
    var depth = 0.0;
    for (var i = 0u; i < count; i++) {
        let deep = (f32(i) + 0.5) / size.z;
        let four = textureSampleLevel(cells, linear_clamp, vec3f(low, deep), 0.0)
            + textureSampleLevel(cells, linear_clamp, vec3f(high.x, low.y, deep), 0.0)
            + textureSampleLevel(cells, linear_clamp, vec3f(low.x, high.y, deep), 0.0)
            + textureSampleLevel(cells, linear_clamp, vec3f(high, deep), 0.0);
        let here = four * (0.25 * room.amount);
        let next = air_depth(f32(i + 1u) / size.z);
        let more = here.a * (next - depth) * slant;
        depth = next;
        // The light within a slice is weakened by the slice itself.
        let stays = exp(-more);
        let share = left * (1.0 - stays);
        light += here.rgb / max(here.a, 1e-7) * share;
        covered += share;
        left *= stays;
        thick += more;
        let seen = light / max(covered, 1e-7);
        if i == 0u {
            textureStore(made, vec3u(corner.xy, 0u), vec4f(seen, 0.0));
        }
        textureStore(made, vec3u(corner.xy, i + 1u), vec4f(seen, thick));
    }
}
