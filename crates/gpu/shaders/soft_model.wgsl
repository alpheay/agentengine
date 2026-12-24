//! pass=opaque blend=none cull=back depth=write shadow=shared
// A solid glTF surface under soft light.
#include "include/model.wgsl"
#include "include/soft.wgsl"

const BLENDED = false;

fn shine() -> vec4f {
    return soft_lit(own_light());
}
