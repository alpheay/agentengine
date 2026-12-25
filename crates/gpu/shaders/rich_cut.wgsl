//! pass=opaque blend=none cull=none depth=write shadow=own
//! define=CUT_AWAY alpha_cut
// Leaves, grass and fences: a surface with holes that is seen from both sides, see `include/rich.wgsl`.
#include "include/rich.wgsl"

override CUT_AWAY: bool = false;

fn blow(paint: f32) {}

@fragment
fn fs(in: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let hole = is_hole(in.mesh_uv);
    let face = normalize(cross(dpdx(in.view_position), dpdy(in.view_position)));
    load_fragment(in.draw, in.clip, in.view_position, front);
    let light = rich_surface(in);
    if CUT_AWAY && hole {
        discard;
    }
    if !front {
        NORMAL = other_side(NORMAL, face);
    }
    if materials[MATERIAL].unshaded != 0u {
        return unlit();
    }
    return soft_lit(light);
}
