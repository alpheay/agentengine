//! pass=opaque blend=none cull=none depth=write shadow=shared
// A solid glTF surface that is seen from both sides.
#include "include/model.wgsl"

const BLENDED = false;

fn shine() -> vec4f {
    return lit();
}
