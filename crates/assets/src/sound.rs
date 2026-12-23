//! Sounds: recordings in 16 bits, QOA, or Ogg Vorbis for music.
use crate::assets::Asset;
use crate::manifest::Kind;
use crate::recipe::SoundSettings;
use crate::{blob, ogg, qoa};
use agentengine_core::{Fault, Result};
use lewton::inside_ogg::OggStreamReader;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// Interleaved 16-bit samples, little endian.
    Pcm16,
    Qoa,
    Vorbis,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub codec: Codec,
    /// Frames per second.
    pub rate: u32,
    pub channels: u32,
    /// Length. One frame has a sample for each channel.
    pub frames: u32,
    /// First and last frame of the part that repeats, as Godot's `loop_begin`
    /// and `loop_end`.
    #[serde(rename = "loop", default, skip_serializing_if = "Option::is_none")]
    pub looped: Option<[u32; 2]>,
    #[serde(skip)]
    data: Vec<u8>,
}

impl Sound {
    pub fn seconds(&self) -> f64 {
        f64::from(self.frames) / f64::from(self.rate)
    }

    /// The encoded bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Decode everything to interleaved samples.
    pub fn samples(&self) -> Result<Vec<i16>> {
        let mut all = Vec::with_capacity(self.frames as usize * self.channels as usize);
        for block in self.stream()? {
            all.extend(block?);
        }
        Ok(all)
    }

    /// Decode piece by piece, for music.
    pub fn stream(&self) -> Result<Stream<'_>> {
        let source = match self.codec {
            Codec::Pcm16 => Decoder::Pcm16(&self.data),
            Codec::Qoa => Decoder::Qoa(&self.data, qoa::info(&self.data)?, 0),
            Codec::Vorbis => {
                Decoder::Vorbis(Box::new(OggStreamReader::new(Cursor::new(&self.data[..])).map_err(vorbis)?))
            }
        };
        Ok(Stream { source, left: self.frames as usize * self.channels as usize })
    }

    pub(crate) fn encode(mut self) -> Result<Vec<u8>> {
        let data = std::mem::take(&mut self.data);
        blob::pack(&self, data)
    }

    /// Make sure that decoding ends, and with the promised number of frames.
    fn checked(self) -> Result<Self> {
        let bad = |what: &str| Err(Fault::new(what).fix("export the sound again"));
        if !(1..=2).contains(&self.channels) || self.rate == 0 || self.frames == 0 {
            return bad("a sound without samples, or with more than two channels");
        }
        if self.looped.is_some_and(|[begin, end]| begin >= end || end > self.frames) {
            return bad("a loop that does not fit the sound");
        }
        let (frames, channels) = (self.frames as usize, self.channels as usize);
        let fits = match self.codec {
            Codec::Pcm16 => self.data.len() == frames * channels * 2,
            Codec::Qoa => qoa::info(&self.data)? == qoa::Info { channels, rate: self.rate, frames },
            Codec::Vorbis => ogg::length(&self.data)? == u64::from(self.frames),
        };
        if fits { Ok(self) } else { bad("the samples do not match the length of the sound") }
    }

    fn with_loop(mut self, wanted: Option<[i64; 2]>) -> Result<Self> {
        let Some(ends) = wanted else { return Ok(self) };
        let [begin, end] = ends.map(|at| if at < 0 { at + i64::from(self.frames) } else { at });
        if begin < 0 || begin >= end || end > i64::from(self.frames) {
            return Err(Fault::new(format!("loop {ends:?} does not fit {} frames", self.frames))
                .fix("correct the loop in assets.toml"));
        }
        self.looped = Some([begin as u32, end as u32]);
        Ok(self)
    }
}

/// The encoded bytes, so that a player can share a loaded sound.
impl AsRef<[u8]> for Sound {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

impl Asset for Sound {
    const KIND: Kind = Kind::Sound;

    fn decode(_path: &str, bytes: &[u8]) -> Result<Self> {
        let (mut sound, data): (Self, _) = blob::unpack(bytes)?;
        sound.data = data;
        sound.checked()
    }
}

fn vorbis(error: lewton::VorbisError) -> Fault {
    Fault::new(format!("damaged Vorbis sound: {error}"))
}

enum Decoder<'a> {
    Pcm16(&'a [u8]),
    /// The file, its headers and the next frame.
    Qoa(&'a [u8], qoa::Info, usize),
    Vorbis(Box<OggStreamReader<Cursor<&'a [u8]>>>),
}

/// Blocks of interleaved samples, a few thousand at a time.
pub struct Stream<'a> {
    source: Decoder<'a>,
    /// Samples still to come. The last Vorbis packet can hold more.
    left: usize,
}

impl Iterator for Stream<'_> {
    type Item = Result<Vec<i16>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.left == 0 {
            return None;
        }
        let mut block = match &mut self.source {
            Decoder::Pcm16(data) => {
                let (now, later) = data.split_at(data.len().min(8192));
                *data = later;
                now.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect()
            }
            Decoder::Qoa(file, info, next) => {
                *next += 1;
                qoa::decode_frame(file, *info, *next - 1)
            }
            Decoder::Vorbis(reader) => match reader.read_dec_packet_itl() {
                Ok(block) => block?,
                Err(error) => {
                    self.left = 0;
                    return Some(Err(vorbis(error)));
                }
            },
        };
        block.truncate(self.left);
        self.left -= block.len();
        Some(Ok(block))
    }
}

pub(crate) fn cook(name: &str, bytes: Vec<u8>, settings: &SoundSettings) -> Result<Sound> {
    if name.ends_with(".qoa") {
        let info = qoa::info(&bytes)?;
        let sound = Sound {
            codec: Codec::Qoa,
            rate: info.rate,
            channels: info.channels as u32,
            frames: info.frames as u32,
            looped: None,
            data: bytes,
        };
        return sound.with_loop(settings.looped)?.checked();
    }
    if name.ends_with(".ogg") {
        return music(bytes)?.with_loop(settings.looped)?.checked();
    }
    let wave = Wave::parse(&bytes)?;
    let (codec, data) = if settings.compress {
        // The reference game scales by 32767 on the way in, so a full-scale
        // sample loses its last bit.
        let samples: Vec<i16> = wave
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| (f64::from(f32::from(i16::from_le_bytes(*b)) / 32768.0) * 32767.0) as i16)
            .collect();
        (Codec::Qoa, qoa::encode(&samples, wave.channels as usize, wave.rate))
    } else {
        (Codec::Pcm16, wave.data.to_vec())
    };
    let frames = (wave.data.len() / 2) as u32 / wave.channels;
    Sound { codec, rate: wave.rate, channels: wave.channels, frames, looped: None, data }
        .with_loop(settings.looped.or(wave.looped))?
        .checked()
}

/// Read the whole file once to know that it has no damage.
fn music(data: Vec<u8>) -> Result<Sound> {
    let frames = ogg::length(&data)?;
    let mut reader = OggStreamReader::new(Cursor::new(&data[..])).map_err(vorbis)?;
    let (rate, channels) = (reader.ident_hdr.audio_sample_rate, u32::from(reader.ident_hdr.audio_channels));
    let mut samples = 0;
    while let Some(block) = reader.read_dec_packet_itl().map_err(vorbis)? {
        samples += block.len() as u64;
    }
    let frames = u32::try_from(frames)
        .ok()
        .filter(|frames| u64::from(*frames) * u64::from(channels) <= samples)
        .ok_or_else(|| Fault::new("the Vorbis sound is shorter than it says").fix("export the sound again"))?;
    drop(reader);
    Ok(Sound { codec: Codec::Vorbis, rate, channels, frames, looped: None, data })
}

struct Wave<'a> {
    channels: u32,
    rate: u32,
    looped: Option<[i64; 2]>,
    data: &'a [u8],
}

impl<'a> Wave<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self> {
        let bad = |what: &str| Fault::new(format!("{what} in a WAV file")).fix("save it as uncompressed 16-bit PCM");
        let word = |b: &[u8], at: usize| b.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
            return Err(bad("no RIFF header"));
        }
        let (mut format, mut looped, mut data) = (None, None, None);
        let mut rest = &bytes[12..];
        while let (Some(name), Some(size)) = (rest.get(..4), word(rest, 4)) {
            let size = size as usize;
            let body = rest.get(8..8 + size).ok_or_else(|| bad("a cut-off chunk"))?;
            match name {
                b"fmt " if size >= 16 => {
                    format = Some((word(body, 0).unwrap_or(0), word(body, 4).unwrap_or(0), body[14]))
                }
                // One forward loop. The others are not used by any asset.
                b"smpl" if word(body, 28) > Some(0) => {
                    let part = |at| word(body, at).ok_or_else(|| bad("a cut-off loop"));
                    if part(40)? != 0 {
                        return Err(bad("a loop that does not run forwards"));
                    }
                    looped = Some([i64::from(part(44)?), i64::from(part(48)?)]);
                }
                b"data" => data = Some(body),
                _ => {}
            }
            rest = rest.get(8 + size + size % 2..).unwrap_or_default();
        }
        let (kind, rate, bits) = format.ok_or_else(|| bad("no format"))?;
        let channels = kind >> 16;
        if kind & 0xffff != 1 || bits != 16 || !(1..=2).contains(&channels) || rate == 0 {
            return Err(bad("an unsupported sample format"));
        }
        let data = data.ok_or_else(|| bad("no samples"))?;
        if data.is_empty() || data.len() % (2 * channels as usize) != 0 {
            return Err(bad("an incomplete frame"));
        }
        Ok(Self { channels, rate, looped, data })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn wave(samples: &[i16], tail: &[u8]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        file.extend(8000u32.to_le_bytes());
        file.extend(16000u32.to_le_bytes());
        file.extend(*b"\x02\0\x10\0data");
        file.extend((samples.len() as u32 * 2).to_le_bytes());
        file.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        file.extend(tail);
        file
    }

    #[test]
    fn plain_samples_and_loops() {
        let raw = SoundSettings { compress: false, looped: Some([0, -1]) };
        let sound = cook("a.wav", wave(&[1, -2, 32767, 4], &[]), &raw).unwrap();
        let sound = Sound::decode("", &sound.encode().unwrap()).unwrap();
        assert_eq!((sound.samples().unwrap(), sound.looped, sound.rate), (vec![1, -2, 32767, 4], Some([0, 3]), 8000));
        let far = SoundSettings { compress: false, looped: Some([0, 9]) };
        assert!(cook("a.wav", wave(&[0; 4], &[]), &far).unwrap_err().cause.contains("does not fit"));

        let mut tail = b"smpl\x3c\0\0\0".to_vec();
        for word in [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 5, 90, 0, 0u32] {
            tail.extend(word.to_le_bytes());
        }
        let sound = cook("a.wav", wave(&[7; 100], &tail), &SoundSettings::default()).unwrap();
        assert_eq!((sound.codec, sound.looped, sound.samples().unwrap().len()), (Codec::Qoa, Some([5, 90]), 100));
    }

    #[test]
    fn damaged_files_are_faults() {
        let good = wave(&[0; 8], &[]);
        for (file, cause) in
            [(&good[..20], "cut-off"), (&good[..50], "cut-off"), (b"", "RIFF"), (&good[..36], "no samples")]
        {
            let fault = cook("a.wav", file.to_vec(), &SoundSettings::default()).unwrap_err();
            assert!(fault.cause.contains(cause), "{fault}");
        }
        assert!(cook("a.ogg", good.clone(), &SoundSettings::default()).unwrap_err().cause.contains("Ogg file"));
        assert!(cook("a.qoa", good, &SoundSettings::default()).unwrap_err().cause.contains("QOA"));
    }
}
