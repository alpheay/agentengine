//! pass=transparent blend=mix cull=none depth=read
// A glTF surface that is mixed with what is behind it, under soft light.
#include "include/model.wgsl"
#include "include/soft.wgsl"

const BLENDED = true;

fn shine() -> vec4f {
    return soft_lit(own_light());
}
