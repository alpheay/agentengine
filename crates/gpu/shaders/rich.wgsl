//! pass=opaque blend=none cull=back depth=write shadow=shared
// A solid surface with more than `soft.wgsl` has, see `include/rich.wgsl`.
#include "include/rich.wgsl"

fn blow(paint: f32) {}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let light = rich_surface(in);
    if materials[MATERIAL].unshaded != 0u {
        return unlit();
    }
    return soft_lit(light);
}
