//! pass=opaque blend=none cull=back depth=write shadow=own
// The same, but the wind moves it.
#include "include/rich.wgsl"

fn blow(paint: f32) {
    sway(paint);
}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    load_fragment(in.draw, in.clip, in.view_position, front);
    let light = rich_surface(in);
    if materials[MATERIAL].unshaded != 0u {
        return unlit();
    }
    return soft_lit(light);
}
