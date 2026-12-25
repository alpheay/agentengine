// Numbers without a pattern, the same on every graphics card. They repeat after a power of two of cells, so that
// a place far from the zero can be reduced first.
fn scatter(cell: vec3i) -> u32 {
    var h = u32(cell.x) * 0x8da6b343u + u32(cell.y) * 0xd8163841u + u32(cell.z) * 0xcb1ab31fu;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return h ^ (h >> 15u);
}
fn scatter1(cell: vec3i) -> f32 {
    return f32(scatter(cell) >> 8u) / 16777216.0;
}
fn scatter2(cell: vec3i) -> vec2f {
    let h = scatter(cell);
    return vec2f(f32(h & 0xffffu), f32(h >> 16u)) / 65536.0;
}

// Soft hills between 0 and 1, a cell wide.
fn hills2(at: vec2f, cells: i32) -> f32 {
    let cell = vec2i(floor(at));
    let part = at - floor(at);
    let t = part * part * (3.0 - 2.0 * part);
    let a = cell & vec2i(cells - 1);
    let b = (cell + 1) & vec2i(cells - 1);
    let up = mix(scatter1(vec3i(a, 0)), scatter1(vec3i(b.x, a.y, 0)), t.x);
    let down = mix(scatter1(vec3i(a.x, b.y, 0)), scatter1(vec3i(b, 0)), t.x);
    return mix(up, down, t.y);
}
fn hills3(at: vec3f, cells: i32) -> f32 {
    let cell = vec3i(floor(at));
    let part = at - floor(at);
    let t = part * part * (3.0 - 2.0 * part);
    let a = cell & vec3i(cells - 1);
    let b = (cell + 1) & vec3i(cells - 1);
    let near = mix(mix(scatter1(a), scatter1(vec3i(b.x, a.yz)), t.x),
                   mix(scatter1(vec3i(a.x, b.y, a.z)), scatter1(vec3i(b.xy, a.z)), t.x), t.y);
    let far = mix(mix(scatter1(vec3i(a.xy, b.z)), scatter1(vec3i(b.x, a.y, b.z)), t.x),
                  mix(scatter1(vec3i(a.x, b.yz)), scatter1(b), t.x), t.y);
    return mix(near, far, t.z);
}
