//! pass=opaque blend=none cull=none depth=write shadow=own
//! define=CUT_AWAY alpha_cut
// A glTF surface with holes where its alpha is low, such as leaves, under soft light.
#include "include/model.wgsl"
#include "include/soft.wgsl"

override CUT_AWAY: bool = false;
const BLENDED = false;

fn shine() -> vec4f {
    return soft_lit(own_light());
}
