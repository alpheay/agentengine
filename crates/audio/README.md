# agentengine-audio

Stereo audio for games. The game supplies player IDs, source buffers and
listener transforms. The simulation has no audio dependency.

- `Mixer::new(rate)` returns a single `Controller` and the real-time mixer.
  Send `play`, `update`, `pause`, `seek`, `stop`, `listener` and `bus` from presentation.
  A `Playback` reports playing state and source position in seconds. Use
  `play_together` and `seek_together` to keep score stems on the same sample.
  Set `Player.start_seconds` when submitting a play with an offset. The first
  mix preserves the attack. Later gain changes ramp over 512 frames.
- `Clip::wav` reads RIFF PCM including smpl loops. `Clip::pcm` takes signed
  8-bit or little-endian 16-bit AudioStreamWAV bytes. `Clip::qoa` takes the
  complete imported QOA payload. `Clip::generated` takes stereo f32 frames.
  Set loop points in source frames with `looping`. Godot can include the
  upper loop point when a run crosses it inside a 128-frame decode block.
- `Music` is a Vorbis file, from a path or from an `Arc` of anything that owns
  its bytes, such as `Arc<[u8]>` or a loaded `agentengine_assets::Sound`. Keep it and
  pass clones: they share the page index as well.
- `Source::ogg_group(stems, looping, start_seconds)` opens and primes the
  stems concurrently. Poll the returned receiver with `try_recv`. Single
  `Source::ogg` calls read headers synchronously and decode on a worker.
  Vorbis seeks use a page and preroll for exact overlap. Live underruns
  advance the transport and discard stale samples on recovery. Offline
  rendering waits for the decoder outside the callback.
- `Spatial` uses a 0.5 global panning strength. Supply an orthonormal
  listener basis. `Bus` zero is master. Each other bus sends to an earlier
  bus. There are 16 buses, 256 voices and 1024 command slots. Full queues
  return a Fault. Overlapping plays of one ID fade the oldest voices first.
- `Output::advance(frames)` drives `Silent`, appends to `Offline.frames` or
  services `Cpal`. Call it every presentation frame even with a live stream.
  CPAL uses the default device rate, retries after loss and advances silently
  without a device. Tests select silence without probing the hardware.
- The callback receives preallocated voices over a wait-free SPSC queue.
  Every accepted play reserves a return slot for deferred destruction.
  Call `Controller::collect` periodically if sending no commands. Filter
  history, cubic resampling and 512-frame gain ramps survive callback splits.

Run `cargo test -p agentengine-audio`. For longer timing runs use
`AGENTENGINE_MIX_SECONDS=20 cargo test -p agentengine-audio positional_32 -- --nocapture`.

The allocation test counts allocations and frees on the callback thread.
