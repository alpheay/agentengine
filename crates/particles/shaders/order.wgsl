// What one picture shows: the living particles of each emitter one after the other, from back to front where it matters.
#include "common.wgsl"

struct Job {
    // The first block, the number of numbers to add up, and where they are.
    first: u32, count: u32, input: u32, output: u32,
    // The items begin after the heads of all emitters.
    heads: u32, shift: u32, tally: u32, pad: u32,
}
@group(0) @binding(0) var<storage, read> particles: array<Particle>;
@group(0) @binding(1) var<storage, read> kinds: array<Kind>;
@group(0) @binding(2) var<storage, read> shows: array<Show>;
@group(0) @binding(3) var<storage, read> blocks: array<vec2u>;
@group(0) @binding(4) var<storage, read_write> sums: array<u32>;
@group(0) @binding(5) var<storage, read_write> order: array<u32>;
@group(0) @binding(6) var<storage, read_write> spare: array<u32>;
@group(0) @binding(7) var<storage, read_write> commands: array<vec4u>;
@group(0) @binding(8) var<uniform> eye: Eye;
@group(0) @binding(9) var<uniform> job: Job;

const HIDDEN = 0xffffffffu;
const PLACES = 20u;

// The place of a particle within its emitter and above that what it is sorted by, or HIDDEN.
fn look(show: Show, p: Particle, offset: u32) -> u32 {
    let k = &kinds[show.kind];
    let age = age_now(p, show.back);
    let tail = show.part == DRAW_TRAIL;
    if p.life <= 0.0 || age < 0.0 || age >= p.life + select(0.0, (*k).linger, tail) {
        return HIDDEN;
    }
    let at = rows_point(show.place, position_now(p, show.back, show.step));
    if !tail && show.part != DRAW_RIBBON {
        var radius = (*k).largest;
        if show.part == DRAW_STRETCHED {
            radius += 0.5 * (*k).by_speed * length(p.moved) / max(min(p.age, show.step), 1e-6);
        }
        for (var i = 0u; i < 4u; i++) {
            if dot(eye.sides[i].xyz, at) + eye.sides[i].w < -radius {
                return HIDDEN;
            }
        }
        if at.z - radius > -eye.nearest {
            return HIDDEN;
        }
    }
    var key = 0u;
    if show.sorted != 0u {
        // Far or old ones first.
        let value = select((-at.z - show.nearest) * show.per_metre, age * show.per_metre, eye.plane != 0u);
        key = u32(4094.0 * (1.0 - clamp(value, 0.0, 1.0)));
    }
    return (key << PLACES) | offset;
}

var<workgroup> bits: array<atomic<u32>, 512>;
fn count_below(first: u32, local: u32) -> u32 {
    var sum = 0u;
    for (var w = 0u; w < local / 32u; w++) {
        sum += countOneBits(atomicLoad(&bits[first + w]));
    }
    return sum + countOneBits(atomicLoad(&bits[first + local / 32u]) & ((1u << (local % 32u)) - 1u));
}

@compute @workgroup_size(64)
fn mark(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let at = job.first + group.x;
    let block = blocks[at];
    let show = shows[block.x];
    let offset = block.y * 64u + local;
    var found = HIDDEN;
    if offset < kinds[show.kind].capacity {
        found = look(show, particles[kinds[show.kind].start + offset], offset);
    }
    spare[at * 64u + local] = found;
    if found != HIDDEN {
        atomicAdd(&bits[0], 1u);
    }
    workgroupBarrier();
    if local == 0u {
        sums[at] = atomicLoad(&bits[0]);
    }
}

// Replace numbers by the sum of those before them, in groups of 256. Then the sums of the groups, and so on.
var<workgroup> held: array<u32, 256>;
@compute @workgroup_size(256)
fn gather(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let i = group.x * 256u + local;
    var own = 0u;
    if i < job.count {
        own = sums[job.input + i];
    }
    held[local] = own;
    workgroupBarrier();
    for (var s = 0u; s < 8u; s++) {
        if ((local >> s) & 1u) != 0u {
            held[local] += held[((local >> s) << s) - 1u];
        }
        workgroupBarrier();
    }
    if i < job.count {
        sums[job.input + i] = held[local] - own;
    }
    if local == 255u {
        sums[job.output + group.x] = held[255];
    }
}
@compute @workgroup_size(256)
fn spread(@builtin(global_invocation_id) id: vec3u) {
    if id.x < job.count {
        sums[job.input + id.x] += sums[job.output + id.x / 256u];
    }
}

// Close the gaps, and keep the order.
@compute @workgroup_size(64)
fn pack(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let at = job.first + group.x;
    let found = spare[at * 64u + local];
    if found != HIDDEN {
        atomicOr(&bits[local / 32u], 1u << (local % 32u));
    }
    workgroupBarrier();
    if found != HIDDEN {
        order[job.heads + sums[at] + count_below(0u, local)] = found;
    }
}
@compute @workgroup_size(1)
fn command(@builtin(global_invocation_id) id: vec3u) {
    let show = shows[id.x];
    let start = sums[show.counts];
    let end = sums[show.counts + show.blocks];
    order[id.x] = job.heads + start;
    commands[id.x] = vec4u(show.vertices, end - start, show.first_vertex, 0u);
}

// Two rounds of sorting by 6 bits. Equal ones keep their order.
fn digit_at(show: Show, block: u32, local: u32) -> vec2u {
    let i = sums[show.counts] + block * 256u + local;
    if i >= sums[show.counts + show.blocks] {
        return vec2u(0u, HIDDEN);
    }
    let item = order[job.heads + i];
    let digit = (item >> job.shift) & 63u;
    atomicOr(&bits[digit * 8u + local / 32u], 1u << (local % 32u));
    return vec2u(item, digit);
}
@compute @workgroup_size(256)
fn tally(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let block = blocks[job.first + group.x];
    let show = shows[block.x];
    digit_at(show, block.y, local);
    workgroupBarrier();
    if local < 64u {
        var sum = 0u;
        for (var w = 0u; w < 8u; w++) {
            sum += countOneBits(atomicLoad(&bits[local * 8u + w]));
        }
        sums[job.tally + show.tally + local * show.tally_blocks + block.y] = sum;
    }
}
@compute @workgroup_size(256)
fn move_items(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let block = blocks[job.first + group.x];
    let show = shows[block.x];
    let item = digit_at(show, block.y, local);
    workgroupBarrier();
    if item.y != HIDDEN {
        let first = job.tally + show.tally;
        let before = sums[first + item.y * show.tally_blocks + block.y] - sums[first];
        spare[job.heads + sums[show.counts] + before + count_below(item.y * 8u, local)] = item.x;
    }
}
