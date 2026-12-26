//! pass=sky
// The plain background of a view that has air and no sky, so that the air is before it too.
#include "include/sky.wgsl"

fn sky() {
    COLOR = frame.air.behind;
}
