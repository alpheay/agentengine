//! pass=opaque blend=none cull=back depth=write shadow=shared
// A solid glTF surface.
#include "include/model.wgsl"

const BLENDED = false;

fn shine() -> vec4f {
    return lit();
}
