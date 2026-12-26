// Light that the solid scene throws from wall to wall. `probes.wgsl` works it out once and keeps it at the points of a
// grid, and a surface mixes the eight probes around it, as far as they see it.
//
// Each probe has six small pictures of how far one sees from it, the faces of a cube. One over the distance along the
// axis of a face changes evenly over the picture of a flat wall, so what lies between two texels is exact there. That
// is why a probe behind a wall gives nothing at all, however thin the wall is.
//
// To ask eight probes for each pixel takes long. So each cell between them has up to 12 parts along each axis, and it is
// known for each who sees all of it and who sees nothing. Nearly always those who see it are one probe, two beside each
// other, four of a side or all eight. Then the card mixes them by itself.
//
// Whoever includes this has the samplers `linear_clamp` and `nearest_clamp`.

// Light that comes to a point from everywhere. For each color a white surface that faces along `n` throws back
// (dot(xyz, n) + w)^2. So it is never below 0, and takes no division.
struct ProbeLight {
    r: vec4f,
    g: vec4f,
    b: vec4f,
}
// What the shader has to know of a grid. These numbers are worked out before, as each pixel needs them.
struct ProbeGrid {
    // From the world to a place between the probes, where the first one is at 0. Then the number of the first one.
    scale: vec3f,
    start: u32,
    shift: vec3f,
    // How far the next color is in `probe_lights`.
    next: f32,
    // The number of the last probe along each axis.
    last: vec3f,
    pad: u32,
    // The middle of the first probe in `probe_lights`, and one over the size of that.
    light: vec3f,
    pad2: u32,
    light_texel: vec3f,
    pad3: u32,
    // How many parts a cell has along each axis, and one over that.
    parts: vec3f,
    pad4: u32,
    part_scale: vec3f,
    pad5: u32,
    // Where the first part is in `probe_parts`, and one over the size of that.
    part: vec3f,
    pad6: u32,
    part_texel: vec3f,
    pad7: u32,
}
const PROBE_GRIDS: u32 = 16u;
struct Probes {
    grids: u32,
    // One over the rows of `probe_depths`.
    texel: f32,
    pad: vec2u,
    // The light outside of all grids.
    outside: ProbeLight,
    all: array<ProbeGrid, PROBE_GRIDS>,
}

@group(2) @binding(8) var<uniform> probes: Probes;
@group(2) @binding(9) var probe_depths: texture_2d<f32>;
// For each color one box of probes above the other: see `ProbeLight`.
@group(2) @binding(10) var probe_lights: texture_3d<f32>;
// Where each probe is, and 0 if it lies within something solid.
@group(2) @binding(11) var<storage, read> probe_homes: array<vec4f>;
// What is known of a part. If the card can mix by itself, each axis has 2 / 5 times the side that it takes: the probe on
// the lower one (-1), on the upper one (1) or both (0), or the one after that (-2 and 2) if none of the cell is in the same
// room. A fifth of the normal of a plane is added to that, and `w` has the place of the plane. Behind it another room
// could begin, so it is dark there. See `known_of` in `probes.wgsl`.
// With -1 in `w` the probes have to be asked one by one, and the others are 16 bits, two for each probe. The first one
// tells that it sees something of the part, and the later one that it does not see all of it. Only the later one is set if
// it is in the same room for sure: then it counts a little where nobody sees anything, as that is a corner which the small
// pictures of the probes do not show well. Around the parts of a grid is one more on each side with all bits.
@group(2) @binding(12) var probe_parts: texture_3d<f32>;

// Texels along a side of a face. The outer ones lie on the edges of the cube.
const PROBE_SIDE: f32 = 16.0;
const PROBE_FACES: u32 = 6u;
// Probes beside each other in `probe_depths`.
const PROBE_COLUMNS: u32 = 16u;
// So many metres away from its surface a point asks what the probes see of it, and as far behind that it is hidden. It
// also goes to the eye, as smooth edges have pixels whose middle lies behind the next wall, and the eye sees the way.
const PROBE_LIFT: f32 = 0.1;
const PROBE_PULL: f32 = 0.05;
const PROBE_SOFT: f32 = 0.08;
// How far from the middle of a part its plane is at most, where 1 is half a side of it. The normal is 0.9 long.
const PROBE_PLANE: f32 = 1.6;

// The root of what a white surface throws back that faces this way.
fn probe_root(light: ProbeLight, to: vec3f) -> vec3f {
    return vec3f(dot(light.r.xyz, to) + light.r.w, dot(light.g.xyz, to) + light.g.w, dot(light.b.xyz, to) + light.b.w);
}

// Which picture a direction goes through, and where, from -1 to 1 to the right and down.
struct ProbeWay {
    face: u32,
    at: vec2f,
    // The way along the axis of that face.
    far: f32,
}
fn probe_way(to: vec3f) -> ProbeWay {
    let size = abs(to);
    let far = max(max(size.x, max(size.y, size.z)), 1e-4);
    if size.x == far {
        return ProbeWay(select(0u, 1u, to.x < 0.0), vec2f(select(to.z, -to.z, to.x < 0.0), -to.y) / far, far);
    }
    if size.y == far {
        return ProbeWay(select(2u, 3u, to.y < 0.0), vec2f(to.x, select(-to.z, to.z, to.y < 0.0)) / far, far);
    }
    return ProbeWay(select(4u, 5u, to.z < 0.0), vec2f(select(-to.x, to.x, to.z < 0.0), -to.y) / far, far);
}
// How much of a point a probe sees.
fn probe_sees(number: u32, at: vec3f) -> f32 {
    let home = probe_homes[number];
    let through = probe_way(at - home.xyz);
    let corner = vec2f(vec2u((number % PROBE_COLUMNS) * PROBE_FACES + through.face, number / PROBE_COLUMNS)) * PROBE_SIDE;
    let texel = corner + 0.5 + (through.at * 0.5 + 0.5) * (PROBE_SIDE - 1.0);
    let whole = vec2f(1.0 / (PROBE_SIDE * f32(PROBE_COLUMNS * PROBE_FACES)), probes.texel);
    let near = textureSampleLevel(probe_depths, linear_clamp, texel * whole, 0.0).r;
    return home.w * saturate(1.0 - (through.far - 1.0 / max(near, 1e-6)) / PROBE_SOFT);
}

// Which of eight probes: it is the later one along the axes whose bits are set.
fn probe_corner(j: u32) -> vec3f {
    return vec3f((vec3u(j) >> vec3u(0u, 1u, 2u)) & vec3u(1u));
}
fn probe_number(grid: ProbeGrid, spot: vec3f) -> u32 {
    let size = grid.last + 1.0;
    return grid.start + u32(spot.x + size.x * (spot.y + size.y * spot.z));
}
// The light at a place between the probes of a grid.
fn probe_at(grid: ProbeGrid, place: vec3f) -> ProbeLight {
    let red = place * grid.light_texel + grid.light;
    return ProbeLight(textureSampleLevel(probe_lights, linear_clamp, red, 0.0),
                      textureSampleLevel(probe_lights, linear_clamp, vec3f(red.x, red.y + grid.next, red.z), 0.0),
                      textureSampleLevel(probe_lights, linear_clamp, vec3f(red.x, red.y + 2.0 * grid.next, red.z), 0.0));
}
// A probe that lies behind the surface knows less about its light, so go away from it within the cell.
fn probe_ahead(part: vec3f, normal: vec3f) -> vec3f {
    return saturate(part + part * (1.0 - part) * normal * 1.5);
}

// The light at a point as roots, for a surface that faces along the normal and for what a mirror there shows, and how sure
// it is. Roots of several probes can be added, so nobody has to keep a whole `ProbeLight`.
struct ProbeSum {
    around: vec3f,
    mirrored: vec3f,
    sure: f32,
}
fn probe_sum_of(light: ProbeLight, normal: vec3f, mirror: vec3f) -> ProbeSum {
    return ProbeSum(probe_root(light, normal), probe_root(light, mirror), 1.0);
}
fn probe_add(sum: ptr<function, ProbeSum>, more: ProbeSum, part: f32) {
    (*sum).around += more.around * part;
    (*sum).mirrored += more.mirrored * part;
    (*sum).sure += more.sure * part;
}
// Ask the probes one by one. `known` is what `probe_parts` has for this place. What is not sure comes from outside.
fn probe_ask(grid: ProbeGrid, at: vec3f, place: vec3f, normal: vec3f, mirror: vec3f, known: vec4f) -> ProbeSum {
    var out: ProbeSum;
    // How many cells the point lies outside of the grid.
    let past = abs(place - grid.last * 0.5) - grid.last * 0.5 - 0.5;
    let outside = max(past.x, max(past.y, past.z));
    if outside >= 0.5 {
        return out;
    }
    let within = clamp(place, vec3f(0.0), grid.last);
    let low = min(floor(within), max(grid.last - 1.0, vec3f(0.0)));
    let part = probe_ahead(within - low, normal);
    // Beyond the grid it may be the other side of a wall.
    let bits = select(dot(vec3u(known.xyz * 127.0 + 0.5), vec3u(1u, 64u, 2048u)), 0xffffu, outside >= 0.0);
    let any = bits | (bits >> 8u);
    // Two beside each other at once. Within the grid also one without a share is asked, as the others may not see the point.
    let little = select(0.0001, 0.0, outside >= 0.0);
    for (var j = 0u; j < 8u; j += 2u) {
        let side = vec2f(vec2u(j >> 1u, j >> 2u) & vec2u(1u));
        let near = select(1.0 - part.yz, part.yz, side == vec2f(1.0));
        let own = vec2u(j, j + 1u);
        var share = max(vec2f(1.0 - part.x, part.x) * near.x * near.y, vec2f(little)) * vec2f((vec2u(any) >> own) & vec2u(1u));
        let least = 0.001 * vec2f(~(vec2u(bits) >> own) & vec2u(1u));
        if share.x > 0.0 && (bits & (256u << j)) != 0u {
            share.x *= max(probe_sees(probe_number(grid, low + vec3f(0.0, side)), at), least.x);
        }
        if share.y > 0.0 && (bits & (512u << j)) != 0u {
            share.y *= max(probe_sees(probe_number(grid, low + vec3f(1.0, side)), at), least.y);
        }
        let both = share.x + share.y;
        if both > 0.0 {
            probe_add(&out, probe_sum_of(probe_at(grid, low + vec3f(share.y / both, side)), normal, mirror), both);
        }
    }
    let one = 1.0 / max(out.sure, 1e-9);
    out.around *= one;
    out.mirrored *= one;
    // Beyond the grid. A surface that faces away from it, as the outer side of a wall does, has the light of outside: a probe
    // that sees it through a door or past a corner is within the house. And the fewer probes see a place, the less they say
    // about it. Both hold from `PROBE_LIFT` on, with no edge before that where the grid ends in the middle of a room.
    let far = saturate(past / (grid.scale * PROBE_LIFT));
    let away = normal * sign(place - grid.last * 0.5) * far;
    let faces = 1.0 - saturate(2.0 * max(away.x, max(away.y, away.z)));
    let seen = saturate(out.sure * exp2(6.0 - 6.0 * max(far.x, max(far.y, far.z))));
    // Within the grid a place that no probe sees is dark.
    out.sure = select(1.0, seen * faces * (1.0 - 2.0 * outside), outside >= 0.0);
    return out;
}
// `is_one` tells that nothing else is in `probe_parts`, so that beyond the grid it gives what is on its edge.
fn probe_sum(grid: ProbeGrid, at: vec3f, normal: vec3f, mirror: vec3f, is_one: bool) -> ProbeSum {
    let place = at * grid.scale + grid.shift;
    if !is_one && any(abs(place - grid.last * 0.5) >= grid.last * 0.5 + 0.5) {
        return probe_ask(grid, at, place, normal, mirror, vec4f(1.0));
    }
    // The part, and the cell by the middle of that. So both fit, however the numbers are rounded.
    let fine = place * grid.parts;
    let own = floor(fine) + 0.5;
    let known = textureSampleLevel(probe_parts, nearest_clamp, own * grid.part_texel + grid.part, 0.0);
    if known.w == -1.0 {
        var out = probe_ask(grid, at, place, normal, mirror, known);
        if is_one {
            out.around = mix(probe_root(probes.outside, normal), out.around, out.sure);
            out.mirrored = mix(probe_root(probes.outside, mirror), out.mirrored, out.sure);
        }
        return out;
    }
    let sides = round(known.xyz * 2.5);
    let low = floor(own * grid.part_scale);
    let sum = probe_sum_of(probe_at(grid, low + clamp(probe_ahead(place - low, normal), sides, sides + 1.0)), normal, mirror);
    let is_open = f32(dot(known.xyz * 5.0 - sides * 2.0, (fine - own) * 2.0) >= known.w * PROBE_PLANE);
    return ProbeSum(sum.around * is_open, sum.mirrored * is_open, 1.0);
}

// The light in the world for a surface that faces along the normal, and what it mirrors. `at` lies before the surface, by
// `PROBE_LIFT` and `PROBE_PULL`. `is_one` tells that there is no second grid. `sure` is below 1 where a part of it is
// `probes.outside`.
fn probe_light(at: vec3f, normal: vec3f, mirror: vec3f, is_one: bool) -> ProbeSum {
    if is_one {
        return probe_sum(probes.all[0], at, normal, mirror, true);
    }
    var out: ProbeSum;
    // The first grid is the finest, and lies over the others.
    for (var i = 0u; i < probes.grids && out.sure < 1.0; i++) {
        let sum = probe_sum(probes.all[i], at, normal, mirror, false);
        let part = sum.sure * (1.0 - out.sure);
        out.around += sum.around * part;
        out.mirrored += sum.mirrored * part;
        out.sure = select(out.sure + part, 1.0, sum.sure >= 1.0);
    }
    out.around += probe_root(probes.outside, normal) * (1.0 - out.sure);
    out.mirrored += probe_root(probes.outside, mirror) * (1.0 - out.sure);
    return out;
}
