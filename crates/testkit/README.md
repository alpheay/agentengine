# agentengine-testkit

Use Image for tightly packed sRGB RGBA8. read_png expands grayscale, RGB and
palette data and strips 16-bit channels to eight bits. write_png emits sRGB.
contact_sheet lays equal-sized images in rows, leaving empty cells transparent.

mismatches counts failing pixel positions. For each direction compare each
pixel with its closest colour in the other image's 3×3 neighbourhood. Accept
a distance of at most 6 in both directions, using the weighted sRGB metric
sqrt((2 ΔR² + 4 ΔG² + 3 ΔB²)/9 + ΔA²). A match requires zero failing positions.
Green carries more weight than blue and red. The local search tolerates
one-pixel rasterization shifts and the threshold allows low-amplitude dither.
Smaller colour errors and changes with a matching neighbour can go undetected.

`skipped(reason)` reports a test that cannot run on this computer. Return right after it.
`own_process!()` starts the test that calls it once more, alone in a process.
`software_world()` keeps tests that draw a whole scene in software from filling the memory.

Run `cargo test -p agentengine-testkit`.
