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
- `Controller::room(slot, Some(Reverb::CAVE))` puts a place into one of two slots:
  early reflections and a tail of sixteen delays with a decay time for low, middle and
  high tones. `sized` and `lasting` fit one of the eight places to a size or a time.
  What a play sends there is `Air.rooms`, in `Player.air` at the start and with
  `Playback::set_air` later. `Air.wall` muffles it. Neither takes a command, so call
  it for each play and picture. A slot that sounds fades out before it changes: use
  the two in turns to go from place to place. Without `air` no output bit changes.
- `Player.at` begins a play at a `Moment`, when another player gets to a place in its
  source, and `stop_at` ends several there, both to the sample. So a piece of music
  changes at a bar. `Player.glide` is how long a change of the volume takes.
- `Bus.duck` makes a bus quieter while a higher one is loud: music under speech.
- What comes out never goes over 1. When many loud sounds together would, all of it is turned down for a moment and
  comes back in a fifth of a second. Below 1 no bit changes.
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

`sixty_four_voices_in_two_rooms -- --nocapture` tells what a block costs with everything on
(a tenth of its time or less, without optimization too).

Nobody has to listen for the rest: the tests measure the decay time in each band, the loudness of tails and
walls, the largest step between two samples while something changes, and count allocations and frees on the
callback thread.
