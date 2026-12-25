# agentengine-video

Pictures become an mp4 that every player, browser and chat can show.

```rust,no_run
use agentengine_video::{Result, Writer};

fn keep(pictures: &[Vec<u8>]) -> Result<()> {
    let mut video = Writer::new("jump.mp4".as_ref(), [1280, 720], 60)?;
    for rgba in pictures {
        video.push(rgba)?;      // four bytes for each pixel
    }
    video.finish()              // now the file is there; without it there is none
}
```

It is H.264 with the colors of a screen (BT.709), a keyframe in each second, and the index at its beginning, so that
it also starts to play while it is loaded. It has no sound.

| System | Encoder |
|---|---|
| macOS | The one of the system (AVFoundation), which uses the media part of the processor. Nothing to install |
| Others, or if that fails | `ffmpeg` with `libx264`, if it is in the path. Otherwise a `Failure` that says so |

Only `agentengine` uses this, for `film --clip`. A game sends its pictures to the tool, so no game is built with an
encoder. There is no code in C, and the bindings to macOS are declarations only.

## Tests

`cargo test -p agentengine-video`: a video is written and its boxes are read back, for the number of pictures, the
length and the size. For ffmpeg a script takes its place and notes what it gets.
