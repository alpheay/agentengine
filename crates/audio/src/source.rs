use crate::music::{Bytes, Music};
use crate::{Clip, Frame, LoopMode};
use agentengine_core::{Fault, Result};
use lewton::inside_ogg::OggStreamReader;
use rtrb::{Consumer, RingBuffer};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, SystemTime},
};

/// A clip is shared. Each live Vorbis stream has its own decoder and read head.
pub struct Source {
    pub(crate) rate: u32,
    data: Data,
}
enum Data {
    Samples(Clip),
    Vorbis(Stream),
}
impl From<Clip> for Source {
    fn from(clip: Clip) -> Self {
        Self { rate: clip.rate, data: Data::Samples(clip) }
    }
}

struct Stream {
    samples: Consumer<(u64, Frame)>,
    end: Arc<AtomicU64>,
    request: Arc<AtomicU64>,
    generation: u64,
    missed: u64,
    start: u32,
    length: u32,
    looping: bool,
}

impl Stream {
    fn finished(&self) -> bool {
        self.end.load(Ordering::Acquire) == self.generation || self.samples.is_abandoned()
    }
    // The transport owns time. Silence already emitted during a stall must
    // consume the corresponding decoded samples when they finally arrive.
    fn catch_up(&mut self) {
        while let Ok(&(generation, _)) = self.samples.peek() {
            if generation == self.generation {
                if self.missed == 0 {
                    break;
                }
                self.missed -= 1;
            }
            let _ = self.samples.pop();
        }
    }
    fn next(&mut self) -> Option<Frame> {
        self.catch_up();
        if self.missed == 0
            && let Ok((generation, frame)) = self.samples.pop()
            && generation == self.generation
        {
            return Some(frame);
        }
        if self.finished() {
            return None;
        }
        self.missed += 1;
        Some([0.; 2])
    }
}

// Godot restarts a Vorbis playback at zero for any offset at or past EOF.
fn start_frame(seconds: f64, rate: u32, length: u32) -> u32 {
    let sample = (seconds * rate as f64) as u32;
    if sample >= length || seconds >= length as f64 / rate as f64 { 0 } else { sample }
}

impl Source {
    /// Length in seconds at the original pitch, before any looping.
    pub fn duration(&self) -> f64 {
        match &self.data {
            Data::Samples(clip) => clip.duration(),
            Data::Vorbis(stream) => stream.length as f64 / self.rate as f64,
        }
    }

    pub(crate) fn start(&mut self, offset: Option<f64>) -> Cursor {
        let mut cursor = Cursor::default();
        if let Data::Vorbis(s) = &self.data
            && offset.is_none_or(|t| start_frame(t, self.rate, s.length) == s.start)
        {
            cursor.index = s.start as i64;
        } else if let Some(t) = offset {
            cursor.seek(self, t);
        }
        cursor
    }
    /// Only Offline and loader workers may wait for file decoding.
    pub(crate) fn prefetch(&mut self, frames: usize) {
        let Data::Vorbis(stream) = &mut self.data else {
            return;
        };
        loop {
            stream.catch_up();
            if stream.finished()
                || stream.samples.slots() >= frames && stream.samples.peek().is_ok_and(|v| v.0 == stream.generation)
            {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Nonblocking score preparation. Poll try_recv on presentation and
    /// publish the primed sources together, in the original order.
    pub fn ogg_group(stems: Vec<Music>, looping: bool, start: f64) -> Result<mpsc::Receiver<Result<Vec<Source>>>> {
        let (send, recv) = mpsc::channel();
        thread::Builder::new().name("score-loader".into()).spawn(move || {
            let result = thread::scope(|scope| -> Result<Vec<Source>> {
                let mut jobs = Vec::new();
                for music in stems {
                    jobs.push(thread::Builder::new().name("stem-loader".into()).spawn_scoped(scope, move || {
                        let mut source = Source::ogg(music.clone(), looping, start)?;
                        source.prefetch(4096);
                        if let Data::Vorbis(s) = &source.data
                            && s.samples.slots() == 0
                        {
                            return Err(music.blame(Fault::new("Failed to prime Vorbis stream")));
                        }
                        Ok(source)
                    })?);
                }
                jobs.into_iter().map(|job| job.join().map_err(|_| Fault::new("Score loader panicked"))?).collect()
            });
            let _ = send.send(result);
        })?;
        Ok(recv)
    }

    /// Read headers and index compressed packets once per file. All PCM decoding
    /// happens on the worker. Use ogg_group to offload opening and indexing too.
    pub fn ogg(music: impl Into<Music>, looping: bool, start: f64) -> Result<Self> {
        let music = music.into();
        let first = music.open().map_err(|e| music.blame(e))?;
        let rate = first.ident_hdr.audio_sample_rate;
        let channels = first.ident_hdr.audio_channels;
        if !(1..=2).contains(&channels) || rate == 0 || rate > 768000 || !start.is_finite() {
            return Err(Fault::new("Unsupported Vorbis format or offset"));
        }
        let index = music.index(&first).map_err(|e| music.blame(e))?;
        let length = index.length;
        let start = start_frame(start, rate, length);
        let (mut tx, rx) = RingBuffer::new(32768);
        let request = Arc::new(AtomicU64::new(start as u64));
        let seek = request.clone();
        let end = Arc::new(AtomicU64::new(u64::MAX));
        let eof = end.clone();
        thread::Builder::new().name("vorbis".into()).spawn(move || {
            let mut decoder = first;
            let mut generation = start as u64;
            let mut skip = seek_decoder(&mut decoder, &music, &index, start as u64);
            let mut decoded = false;
            'packets: loop {
                if tx.is_abandoned() {
                    break;
                }
                let target = seek.load(Ordering::Acquire);
                if target != generation {
                    generation = target;
                    let Ok(next) = music.open() else { break };
                    decoder = next;
                    skip = seek_decoder(&mut decoder, &music, &index, target & 0xffff_ffff);
                    decoded = false;
                }
                let packet = match decoder.read_dec_packet_generic::<Vec<Vec<f32>>>() {
                    Ok(Some(p)) if p.len() == channels as usize => p,
                    Ok(None) if looping && decoded => {
                        let Ok(next) = music.open() else { break };
                        decoder = next;
                        decoded = false;
                        skip = 0;
                        continue;
                    }
                    Ok(None) => {
                        // Keep the decoder seekable through the last buffered frame.
                        eof.store(generation, Ordering::Release);
                        while seek.load(Ordering::Acquire) == generation {
                            if tx.is_abandoned() {
                                break 'packets;
                            }
                            thread::sleep(Duration::from_millis(2));
                        }
                        continue;
                    }
                    _ => break,
                };
                for (&l, &r) in packet[0].iter().zip(&packet[channels as usize - 1]) {
                    decoded = true;
                    if skip > 0 {
                        skip -= 1;
                        continue;
                    }
                    while tx.push((generation, [l, r])).is_err() {
                        if tx.is_abandoned() {
                            break 'packets;
                        }
                        if generation != seek.load(Ordering::Acquire) {
                            continue 'packets;
                        }
                        thread::sleep(Duration::from_millis(2));
                    }
                }
            }
        })?;
        Ok(Self {
            rate,
            data: Data::Vorbis(Stream {
                samples: rx,
                end,
                request,
                generation: start as u64,
                missed: 0,
                start,
                length,
                looping,
            }),
        })
    }
}

pub(crate) type Decoder = OggStreamReader<Bytes>;

pub(crate) struct PageIndex {
    // Ogg page granule -> source frames produced at this page boundary.
    pages: Vec<(u64, u64)>,
    length: u32,
}

struct CachedIndex {
    stamp: (SystemTime, u64),
    index: OnceLock<Result<Arc<PageIndex>>>,
}

impl PageIndex {
    /// The index of a file, which `scan` makes when the file is new or has changed.
    pub(crate) fn of_file(path: &Path, scan: impl FnOnce() -> Result<Self>) -> Result<Arc<Self>> {
        // Only loaders touch this cache. Different files can scan in parallel.
        static CACHE: LazyLock<Mutex<HashMap<PathBuf, Arc<CachedIndex>>>> = LazyLock::new(Mutex::default);
        let path = path.canonicalize()?;
        let meta = path.metadata()?;
        let stamp = (meta.modified()?, meta.len());
        let entry = {
            let mut cache = CACHE.lock().map_err(|_| Fault::new("Vorbis index cache poisoned"))?;
            let entry = cache.entry(path).or_insert_with(|| Arc::new(CachedIndex { stamp, index: OnceLock::new() }));
            if entry.stamp != stamp {
                *entry = Arc::new(CachedIndex { stamp, index: OnceLock::new() });
            }
            entry.clone()
        };
        entry.index.get_or_init(|| scan().map(Arc::new)).clone()
    }

    pub(crate) fn scan(music: &Music, decoder: &Decoder) -> Result<Self> {
        let mut packets = music.open()?.into_inner();
        let mut pages = Vec::new();
        let mut frames = 0u64;
        let mut first = true;
        while let Some(packet) = packets.read_packet().map_err(|e| Fault::new(e.to_string()))? {
            // Packet zero primes the overlap window without emitting samples.
            if !first {
                frames += lewton::audio::get_decoded_sample_count(&decoder.ident_hdr, &decoder.setup_hdr, &packet.data)
                    .map_err(|e| Fault::new(e.to_string()))? as u64;
            }
            first = false;
            if packet.last_in_stream() {
                // The final granule trims encoder padding from the last packet.
                let length = packet.absgp_page();
                if length == 0 || length > frames || length > u32::MAX as u64 {
                    return Err(Fault::new("Invalid Vorbis stream length"));
                }
                pages.push((length, length));
                return Ok(Self { pages, length: length as u32 });
            }
            if packet.last_in_page() {
                pages.push((packet.absgp_page(), frames));
            }
        }
        Err(Fault::new("Missing final Vorbis page"))
    }

    fn page_end(&self, granule: u64) -> Option<u64> {
        self.pages.binary_search_by_key(&granule, |p| p.0).ok().map(|i| self.pages[i].1)
    }
}

// Seek early enough to rebuild the overlap window. In the score, granules
// sometimes undercount decoded frames by 128. Use them only as page IDs.
fn seek_decoder(decoder: &mut Decoder, music: &Music, index: &PageIndex, target: u64) -> u64 {
    let preroll = 2 * decoder.ident_hdr.audio_sample_rate as u64;
    if target <= preroll {
        return target;
    }
    if decoder.seek_absgp_pg(target - preroll).is_ok() {
        while let Ok(Some(_)) = decoder.read_dec_packet_generic::<Vec<Vec<f32>>>() {
            if let Some(page_end) = decoder.get_last_absgp() {
                if let Some(page_end) = index.page_end(page_end)
                    && page_end <= target
                {
                    return target - page_end;
                }
                break;
            }
        }
    }
    // A sparse stream can have a page longer than the preroll interval.
    if let Ok(first) = music.open() {
        *decoder = first;
    }
    target
}

const ONE: u64 = 65536;
#[derive(Default)]
pub struct Cursor {
    index: i64,
    reverse: bool,
    block: u8,
    history: [Frame; 4],
    fraction: u64,
    tail: u8,
    started: bool,
}
impl Cursor {
    pub fn seek(&mut self, source: &mut Source, seconds: f64) {
        *self = Self::default();
        match &mut source.data {
            Data::Samples(c) => {
                let sample = (seconds * source.rate as f64) as u32;
                self.index = if sample as usize >= c.frames.len() {
                    ((c.duration() - 0.001).max(0.) * source.rate as f64) as i64
                } else {
                    sample as i64
                };
            }
            Data::Vorbis(s) => {
                let sample = start_frame(seconds, source.rate, s.length);
                s.generation = (s.generation.wrapping_add(1 << 32) & !0xffff_ffff) | sample as u64;
                s.missed = 0;
                s.request.store(s.generation, Ordering::Release);
                self.index = sample as i64;
            }
        }
    }
    pub fn position(&self, rate: u32) -> f64 {
        self.index as f64 / rate as f64
    }
    pub fn step(rate: u32, pitch: f32, output: u32) -> u64 {
        (((rate as f32 * pitch) as f64 / output as f64) * ONE as f64).clamp(1., (ONE * 256) as f64) as u64
    }

    // Godot checks the upper limit before each 128-frame decode block,
    // but includes the sample at that limit when a run crosses it.
    fn clip_frame(&mut self, c: &Clip) -> Option<Frame> {
        let begin = c.begin as i64;
        let end = c.end as i64;
        if c.mode == LoopMode::Backward {
            self.reverse = true;
        }
        if c.mode != LoopMode::Disabled {
            if self.reverse && self.index < begin {
                if c.mode == LoopMode::PingPong {
                    self.reverse = false;
                    self.index = 2 * begin - self.index;
                } else {
                    self.index = end - (begin - self.index);
                }
            } else if !self.reverse
                && (self.index > end || self.index == end && (self.block == 0 || end == c.frames.len() as i64))
            {
                if c.mode == LoopMode::PingPong {
                    self.reverse = true;
                    self.index = (2 * end - self.index).min(c.frames.len() as i64 - 1);
                } else {
                    self.index = begin + (self.index - end) % (end - begin);
                }
            }
        }
        let frame = *c.frames.get(self.index as usize)?;
        self.index += if self.reverse { -1 } else { 1 };
        self.block = (self.block + 1) % 128;
        Some(frame)
    }
    fn read(&mut self, source: &mut Source) -> Option<Frame> {
        match &mut source.data {
            Data::Samples(c) => self.clip_frame(c),
            Data::Vorbis(stream) => {
                let frame = stream.next()?;
                self.index += 1;
                if stream.looping && self.index == stream.length as i64 {
                    self.index = 0;
                }
                Some(frame)
            }
        }
    }

    /// Output frames until the moment of the source at `seconds` is read: 0 when that has just been, or
    /// never comes. A loop comes back to it.
    pub(crate) fn until(&self, source: &Source, seconds: f64, step: u64) -> usize {
        let span = match &source.data {
            Data::Samples(c) if c.mode == LoopMode::Forward => Some((c.begin as i64, c.end as i64)),
            Data::Vorbis(s) if s.looping => Some((0, i64::from(s.length))),
            _ => None,
        };
        let mut target = (seconds * f64::from(source.rate)).round() as i64;
        if let Some((begin, end)) = span {
            if target >= end {
                target = begin + (target - end) % (end - begin);
            }
            // A little late is now. More is meant for the next round.
            if target < self.index - i64::from(source.rate / 2).min((end - begin) / 4) {
                target += end - begin;
            }
        }
        let read = if self.started { self.fraction } else { ONE };
        let left = (target + 1 - self.index).max(0) as u64 * ONE;
        left.saturating_sub(read).div_ceil(step) as usize
    }

    /// 16.16 phase and four-point cubic interpolation with two frames of latency.
    pub fn sample(&mut self, source: &mut Source, step: u64) -> Option<Frame> {
        while !self.started || self.fraction >= ONE {
            if self.started {
                self.fraction -= ONE;
            }
            self.started = true;
            let next = match self.read(source) {
                Some(f) => f,
                None if self.tail < 2 => {
                    self.tail += 1;
                    [0.; 2]
                }
                None => return None,
            };
            self.history.rotate_left(1);
            self.history[3] = next;
        }
        let t = self.fraction as f32 / ONE as f32;
        self.fraction += step;
        let h11 = t * t * (t - 1.);
        let z = t * t - h11;
        let [a, b, c, d] = self.history;
        Some(std::array::from_fn(|i| {
            b[i] + (c[i] - b[i]) * (z - h11) + ((c[i] - a[i]) * (t - z) + (d[i] - b[i]) * h11) * 0.5
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_seeks(name: &str, music: &Music) {
        let mut decoder = music.open().unwrap();
        let index = music.index(&decoder).unwrap();
        let mut packets = music.open().unwrap().into_inner();
        let mut full = Vec::with_capacity(index.length as usize);
        let mut targets = vec![0, 64724, 1244890, 1481401];
        let mut previous = 0;
        while let Some(pcm) = decoder.read_dec_packet_generic::<Vec<Vec<f32>>>().unwrap() {
            full.extend(pcm[0].iter().zip(pcm.last().unwrap()).map(|(&l, &r)| [l, r]));
            let packet = packets.read_packet().unwrap().unwrap();
            if packet.last_in_page() {
                let granule = packet.absgp_page();
                assert_eq!(index.page_end(granule), Some(full.len() as u64));
                if granule != full.len() as u64 {
                    // Pick a target whose two-second preroll lands on this page.
                    let target = (granule + previous) / 2 + 48000;
                    assert!(target + 512 < index.length as u64);
                    targets.push(target as usize);
                }
                previous = granule;
            }
        }
        assert_eq!(full.len(), index.length as usize);
        eprintln!("{name}: {} pages, {} granule mismatches", index.pages.len(), targets.len() - 1);
        for start in targets {
            let mut stream = Source::ogg(music.clone(), true, (start as f64 + 0.25) / 24000.).unwrap();
            let mut cursor = stream.start(None);
            stream.prefetch(512);
            for (i, frame) in full[start..start + 512].iter().enumerate() {
                assert_eq!(cursor.read(&mut stream).as_ref(), Some(frame), "{name} start {start} + {i}");
            }
        }
    }

    #[test]
    fn seeks_match_a_full_decode() {
        for name in ["low", "high"] {
            for music in crate::tests::stem(name) {
                check_seeks(name, &music);
            }
        }
    }
}
