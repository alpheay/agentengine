// Constants and small functions every shader may use.
const PI: f32 = 3.14159265358979;
const TAU: f32 = 6.28318530717959;
const E: f32 = 2.71828182845905;

// The remainder with the sign of the divisor, unlike the % operator.
fn mod1(x: f32, y: f32) -> f32 { return x - y * floor(x / y); }
fn mod2(x: vec2f, y: vec2f) -> vec2f { return x - y * floor(x / y); }
fn mod3(x: vec3f, y: vec3f) -> vec3f { return x - y * floor(x / y); }
fn mod4(x: vec4f, y: vec4f) -> vec4f { return x - y * floor(x / y); }

fn mat2_scale(s: f32) -> mat2x2f { return mat2x2f(s, 0.0, 0.0, s); }
fn mat3_scale(s: f32) -> mat3x3f { return mat3x3f(s, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, s); }
fn mat4_scale(s: f32) -> mat4x4f {
    return mat4x4f(s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s);
}
fn mat3_from4(m: mat4x4f) -> mat3x3f { return mat3x3f(m[0].xyz, m[1].xyz, m[2].xyz); }
fn mat4_from3(m: mat3x3f) -> mat4x4f {
    return mat4x4f(vec4f(m[0], 0.0), vec4f(m[1], 0.0), vec4f(m[2], 0.0), vec4f(0.0, 0.0, 0.0, 1.0));
}

// The inverse transpose times the determinant: right for normals, whose length
// is normalized later, and defined even for a flat matrix.
fn cofactor(m: mat3x3f) -> mat3x3f {
    return mat3x3f(cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1]));
}
fn inverse3(m: mat3x3f) -> mat3x3f {
    return transpose(cofactor(m)) * (1.0 / determinant(m));
}
// For affine transforms, whose last row is 0, 0, 0, 1.
fn inverse4(m: mat4x4f) -> mat4x4f {
    let r = inverse3(mat3_from4(m));
    return mat4x4f(vec4f(r[0], 0.0), vec4f(r[1], 0.0), vec4f(r[2], 0.0), vec4f(-(r * m[3].xyz), 1.0));
}

// The fast approximations the materials were tuned against.
fn linear_to_srgb(c: vec3f) -> vec3f {
    return max(vec3f(1.055) * pow(max(c, vec3f(0.0)), vec3f(0.416666667)) - vec3f(0.055), vec3f(0.0));
}
fn srgb_to_linear(c: vec3f) -> vec3f {
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}
