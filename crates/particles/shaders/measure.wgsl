// Numbers for a report. Each block writes its own row, and the CPU adds them up.
#include "common.wgsl"

struct Row {
    low: vec3f, alive: u32,
    high: vec3f, aged: u32,
    killed: u32, seen: u32, unborn: u32, pad: u32,
}
struct Job { first: u32, }
const COLUMNS = 64u;
const LINES = 36u;

@group(0) @binding(0) var<storage, read> particles: array<Particle>;
@group(0) @binding(1) var<storage, read> kinds: array<Kind>;
@group(0) @binding(2) var<storage, read> shows: array<Show>;
@group(0) @binding(3) var<storage, read> blocks: array<vec2u>;
@group(0) @binding(4) var<storage, read> tables: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> rows: array<Row>;
// For each emitter how many layers lie over each cell of the picture, in parts of 1024.
@group(0) @binding(6) var<storage, read_write> cells: array<atomic<u32>>;
@group(0) @binding(7) var<uniform> eye: Eye;
@group(0) @binding(8) var<uniform> job: Job;

var<workgroup> alive: atomic<u32>;
var<workgroup> aged: atomic<u32>;
var<workgroup> killed: atomic<u32>;
var<workgroup> seen: atomic<u32>;
var<workgroup> low: array<vec3f, 64>;
var<workgroup> high: array<vec3f, 64>;

// Spread the area of a particle over the cells below it.
fn cover(index: u32, center: vec3f, half: vec2f) -> bool {
    let clip = eye.clip * vec4f(center, 1.0);
    if clip.w <= 0.0 || -center.z < eye.nearest {
        return false;
    }
    let at = (clip.xy / clip.w * vec2f(0.5, -0.5) + 0.5) * vec2f(f32(COLUMNS), f32(LINES));
    let size = abs(vec2f(eye.clip[0].x, eye.clip[1].y)) * half / clip.w * 0.5 * vec2f(f32(COLUMNS), f32(LINES));
    let a = max(at - size, vec2f(0.0));
    let b = min(at + size, vec2f(f32(COLUMNS), f32(LINES)));
    if any(a >= b) {
        return false;
    }
    let first = vec2u(a);
    let last = min(vec2u(ceil(b)), vec2u(COLUMNS, LINES));
    for (var y = first.y; y < last.y; y++) {
        for (var x = first.x; x < last.x; x++) {
            let cell = vec2f(f32(x), f32(y));
            let part = max(min(b, cell + 1.0) - max(a, cell), vec2f(0.0));
            atomicAdd(&cells[(index * LINES + y) * COLUMNS + x], u32(part.x * part.y * 1024.0 + 0.5));
        }
    }
    return true;
}

@compute @workgroup_size(64)
fn measure(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) local: u32) {
    let block = blocks[job.first + group.x];
    let show = shows[block.x];
    let k = &kinds[show.kind];
    let offset = block.y * 64u + local;
    low[local] = vec3f(1e30);
    high[local] = vec3f(-1e30);
    if offset < (*k).capacity {
        let p = particles[(*k).start + offset];
        let age = p.age - show.back;
        if p.life > 0.0 && age >= 0.0 {
            if age < p.life {
                atomicAdd(&alive, 1u);
                let center = position_now(p, show.back, show.step);
                low[local] = rows_point(show.world, center);
                high[local] = low[local];
                let row = (*k).table + PALETTE + 2u * u32(age / p.life * f32(SAMPLES - 1u)) + 1u;
                let size = mix((*k).size.x, (*k).size.y, random(p.number, (*k).seed, CHANNEL_LIFE).y) * tables[row].x;
                var half = vec2f((*k).aspect, 1.0) * (0.5 * size);
                if (*k).draw == DRAW_STRETCHED {
                    half.y = max(half.y, 0.5 * (*k).by_speed * length(p.moved) / max(min(p.age, show.step), 1e-6));
                    half = vec2f(sqrt(half.x * half.y));
                }
                if cover(show.index, rows_point(show.place, center), half) {
                    atomicAdd(&seen, 1u);
                }
            } else if p.age < (*k).life.y + show.step {
                // Older ones may be gone or not, which depends on how the picture came about.
                if (p.flags & KILLED) != 0u { atomicAdd(&killed, 1u); } else { atomicAdd(&aged, 1u); }
            }
        }
    }
    workgroupBarrier();
    if local == 0u {
        var row: Row;
        row.low = low[0];
        row.high = high[0];
        for (var i = 1u; i < 64u; i++) {
            row.low = min(row.low, low[i]);
            row.high = max(row.high, high[i]);
        }
        row.alive = atomicLoad(&alive);
        row.aged = atomicLoad(&aged);
        row.killed = atomicLoad(&killed);
        row.seen = atomicLoad(&seen);
        rows[job.first + group.x] = row;
    }
}
