// What `occlusion.wgsl` has found out about the light from everywhere.

// 0 without it, 1 for what is solid, and 2 for what blends and may be far in front of the scene that was measured.
override OCCLUDED: u32 = 0u;

// How much of it arrives at this point of a surface, and how far away the measured surface was.
@group(2) @binding(4) var ambient_picture: texture_2d<f32>;

// The same for the pixel that is worked out, after `lit`.
var<private> SEEN: f32 = 1.0;

fn ambient_seen() -> f32 {
    let small = vec2f(textureDimensions(ambient_picture));
    // Half of the picture, or all of it.
    let step = select(2.0, 1.0, small.x >= frame.viewport.x);
    let at = SCREEN_UV * frame.viewport / step;
    let corner = clamp(floor(at + 0.5), vec2f(1.0), max(small - 1.0, vec2f(1.0)));
    let part = saturate(at - corner + 0.5);
    let seen = textureGather(0, ambient_picture, linear_clamp, corner / small);
    let there = textureGather(1, ambient_picture, linear_clamp, corner / small);
    // Where this surface is at each of the four, if it goes on as here.
    let own = SCREEN_UV * frame.viewport;
    let x = (corner.x + vec4f(-0.5, 0.5, 0.5, -0.5)) * step - own.x;
    let y = (corner.y + vec4f(0.5, 0.5, -0.5, -0.5)) * step - own.y;
    let slope = vec2f(dpdx(VERTEX.z), dpdy(VERTEX.z)) / (frame.pixel * frame.viewport);
    let here = -(VERTEX.z + slope.x * x + slope.y * y);
    let apart = (there - here) / (0.01 * abs(VERTEX.z) + 0.02);
    let near = vec4f(1.0 - part.x, part.x, part.x, 1.0 - part.x) * vec4f(part.y, part.y, 1.0 - part.y, 1.0 - part.y);
    let weight = near / (1.0 + apart * apart * apart * apart) + 1e-5 / (1.0 + apart * apart);
    let all = dot(weight, vec4f(1.0));
    let light = dot(weight, seen) / all;
    // Nobody has measured what blends.
    return select(light, mix(1.0, light, saturate(all * 4.0)), OCCLUDED == 2u);
}

// Light that is thrown from bright surface to bright surface arrives in a corner after all, and takes on the color.
// The fit is from the paper that `occlusion.wgsl` names.
fn thrown_back(seen: f32, albedo: vec3f) -> vec3f {
    let a = 2.0404 * albedo - 0.3324;
    let b = -4.7951 * albedo + 0.6417;
    let c = 2.7552 * albedo + 0.6903;
    return max(vec3f(seen), ((seen * a + b) * seen + c) * seen);
}

// The same for what is mirrored (Lagarde and de Rousiers, "Moving Frostbite to Physically Based Rendering", 2014).
fn mirror_seen(seen: f32, facing: f32, roughness: f32) -> f32 {
    return saturate(pow(saturate(facing) + seen, exp2(-16.0 * roughness - 1.0)) - 1.0 + seen);
}
