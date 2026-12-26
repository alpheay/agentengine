//! pass=transparent blend=mix cull=back depth=read
// A solid surface that fades out of the way of the eye, with all that `include/rich.wgsl` knows. No wind blows on it:
// the first number of that says how much of the surface is left. With the second it is not mixed with what is behind it:
// so many of its pixels are there, and the others are not.
#include "include/rich.wgsl"

fn blow(paint: f32) {}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let hole = is_hole(in.mesh_uv);
    load_fragment(in.draw, in.clip, in.view_position, front);
    let light = rich_surface(in);
    var left = materials[MATERIAL].sway.x;
    let sieve = materials[MATERIAL].sway.y != 0.0;
    if hole || (sieve && is_sieved(in.clip.xy, 1.0 - left)) {
        discard;
    }
    left = select(left, 1.0, sieve);
    if materials[MATERIAL].unshaded != 0u {
        let color = unlit_surface();
        return vec4f(surface_exit(color).rgb, scene_alpha(left, surface_held(color).rgb));
    }
    let color = soft_surface(light);
    return vec4f(surface_exit(color).rgb, scene_alpha(left, surface_held(color).rgb));
}
