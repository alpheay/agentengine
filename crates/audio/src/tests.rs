use super::*;
use agentengine_core::Vec3;

/// 192 seconds of slowly swelling chords at 24 kHz, made for these tests.
const STEMS: [&str; 4] = ["low", "high", "low", "high"];

/// A stem of the score as a file, and in memory.
pub(crate) fn stem(name: &str) -> [Music; 2] {
    let path = format!("fixtures/{name}.ogg");
    let bytes: std::sync::Arc<[u8]> = std::fs::read(&path).unwrap().into();
    [path.as_str().into(), bytes.into()]
}
/// The whole score in both forms.
fn scores() -> [Vec<Music>; 2] {
    [0, 1].map(|form| STEMS.map(|name| stem(name)[form].clone()).into())
}

fn constant() -> Clip {
    Clip::generated(48000, vec![[0.5, -0.5]; 4096]).unwrap().looping(LoopMode::Forward, 0, 4096).unwrap()
}

#[test]
fn ramps_seek_polyphony_and_buses() {
    let (mut c, m) = Mixer::new(48000);
    let mut out = Offline::new(m);
    let mut p = Player { bus: 2, polyphony: 2, ..Default::default() };
    c.bus(2, Bus { send: 1, ..Default::default() }).unwrap();
    assert!(c.bus(1, Bus { send: 2, ..Default::default() }).is_err());
    let a = c.play(p, constant()).unwrap();
    out.advance(513);
    assert_eq!(out.frames[512], [0.5, -0.5]);
    p.volume_db = linear_to_db(0.5);
    c.update(p).unwrap();
    c.seek(p.id, 0.01).unwrap();
    out.advance(256);
    out.advance(256);
    assert_eq!(a.position(), Some(992. / 48000.));
    assert_eq!(out.frames[513 + 256], [0.375, -0.375]);
    let b = c.play(p, constant()).unwrap();
    let d = c.play(p, constant()).unwrap();
    out.advance(513);
    assert!(!a.playing() && b.playing() && d.playing());
    assert_eq!(out.frames.last(), Some(&[0.5, -0.5]));
    c.bus(1, Bus { mute: true, ..Default::default() }).unwrap();
    out.advance(513);
    assert_eq!(out.frames.last(), Some(&[0.; 2]));
    c.stop(p.id).unwrap();
    out.advance(512);
    assert!(!b.playing() && !d.playing());
}

#[test]
fn pressure_reclaims_and_recovers() {
    let (mut c, mut m) = Mixer::new(48000);
    let clip = constant();
    for _ in 0..1024 {
        c.play(Player::default(), clip.clone()).unwrap();
    }
    assert!(c.play(Player::default(), clip.clone()).is_err());
    m.mix(&mut [[0.; 2]; 512]);
    assert!(c.play(Player::default(), clip).is_ok());
}

#[test]
fn pcm_and_truncated_files() {
    assert_eq!(Clip::pcm(24000, 2, 8, &[0, 128]).unwrap().frames(), &[[0., -32768. / 32767.]]);
    // One channel at 24 kHz with one slice of 20 samples, whose residuals are all the smallest.
    let mut qoa = b"qoaf\0\0\0\x14\x01\0\x5d\xc0\0\x14\0\x20".to_vec();
    qoa.extend([0; 24]);
    assert_eq!(Clip::qoa(&qoa).unwrap().frames().len(), 20);
    for n in [0, 1, 8, 32, qoa.len() - 1] {
        assert!(Clip::qoa(&qoa[..n]).is_err());
    }
    assert!(Clip::wav(b"RIFF").is_err());
    assert!(Clip::pcm(24000, 2, 16, &[0, 128]).is_err());
    assert!(Clip::generated(0, vec![[0.; 2]]).is_err());
}

#[test]
fn stream_score_in_phase() {
    scores().into_iter().for_each(stream_in_phase);
}
fn stream_in_phase(score: Vec<Music>) {
    let (mut c, m) = Mixer::new(48000);
    let mut out = Offline::new(m);
    let stems = score
        .into_iter()
        .enumerate()
        .map(|(i, music)| (Player { id: i as u32, ..Default::default() }, Source::ogg(music, true, 0.).unwrap()));
    let handles = c.play_together(stems).unwrap();
    out.advance(8192);
    for h in handles {
        assert_eq!(h.position(), Some(4096. / 24000.));
    }
    assert!(out.frames.iter().flatten().any(|x| x.abs() > 1e-6));
}

#[test]
fn positional_32() {
    let (mut c, mut mixer) = Mixer::new(48000);
    let clip = constant();
    for id in 0..32 {
        let spatial = Spatial { position: Vec3::new(id as f32 - 16., 1., -18.), ..Default::default() };
        c.play(
            Player {
                id,
                spatial: Some(spatial),
                pitch: 0.87 + id as f32 / 100.,
                volume_db: -36.,
                ..Default::default()
            },
            clip.clone(),
        )
        .unwrap();
    }
    let mut block = [[0.; 2]; 480];
    let seconds =
        std::env::var("AGENTENGINE_MIX_SECONDS").ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).clamp(1, 60);
    let start = std::time::Instant::now();
    for _ in 0..100 * seconds {
        mixer.mix(&mut block);
        std::hint::black_box(&block);
    }
    eprintln!("32 spatial voices, {} frames in {:?}", 48000 * seconds, start.elapsed());
    assert!(block[479][0] > 0. && block[479][1] < 0.);
}

#[test]
fn offline_vorbis_seek_matches_prebuffered_start() {
    stem("low").into_iter().for_each(seek_matches_start);
}
fn seek_matches_start(music: Music) {
    let render = |start: f64, seek: bool| {
        let (mut c, m) = Mixer::new(24000);
        let mut out = Offline::new(m);
        let handle = c.play(Player::default(), Source::ogg(music.clone(), false, start).unwrap()).unwrap();
        if seek {
            c.seek(0, 0.25).unwrap();
        }
        out.advance(40000);
        assert_eq!(handle.position(), Some(46000. / 24000.));
        out.frames
    };
    assert_eq!(render(0.25, false), render(0., true));
}

#[test]
fn offset_and_pause_are_per_play_and_per_player() {
    let (mut c, mut m) = Mixer::new(48000);
    let clip = Clip::generated(48000, (0..48000).map(|i| if i < 4800 { [1.; 2] } else { [0.; 2] }).collect::<Vec<_>>())
        .unwrap();
    let p = Player { start_seconds: Some(0.5), polyphony: 2, ..Default::default() };
    let first = c.play(p, clip.clone()).unwrap();
    let mut block = [[0.; 2]; 480];
    m.mix(&mut block);
    assert!(block.iter().all(|&v| v == [0.; 2]));
    let second = c.play(Player { start_seconds: Some(0.), ..p }, clip).unwrap();
    m.mix(&mut block);
    assert_eq!(block[2], [1.; 2]);
    assert_eq!(first.position(), Some(0.52));
    assert_eq!(second.position(), Some(0.01));
    c.pause(p.id, true).unwrap();
    let mut fade = [[0.; 2]; 512];
    m.mix(&mut fade);
    assert_eq!(fade[511], [1. / 512.; 2]);
    m.mix(&mut block);
    assert_eq!(first.position(), Some((24960. + 512.) / 48000.));
    assert_eq!(second.position(), Some((480. + 512.) / 48000.));
    assert!(block.iter().all(|&v| v == [0.; 2]));
    c.pause(p.id, false).unwrap();
    m.mix(&mut block);
    assert_eq!(first.position(), Some((25440. + 512.) / 48000.));
    assert_eq!(second.position(), Some((960. + 512.) / 48000.));
}

#[test]
fn stalled_stems_rejoin_the_same_sample() {
    scores().into_iter().for_each(stall);
}
fn stall(score: Vec<Music>) {
    let sources = Source::ogg_group(score.clone(), true, 0.).unwrap().recv().unwrap().unwrap();
    let (mut c, m) = Mixer::new(48000);
    let handles = c
        .play_together(sources.into_iter().enumerate().map(|(i, s)| (Player { id: i as u32, ..Default::default() }, s)))
        .unwrap();
    let mut silent = Silent(m);
    silent.advance(48000 * 4);
    for handle in &handles {
        assert_eq!(handle.position(), Some(4.));
    }
    c.seek_together(&[0, 1, 2, 3], 100.).unwrap();
    silent.advance(48000);
    for handle in &handles {
        assert_eq!(handle.position(), Some(101.));
    }
    let mut recovered = Offline::new(silent.0);
    recovered.advance(4800);
    for handle in &handles {
        assert_eq!(handle.position(), Some(101.1));
    }
    let (mut control, m) = Mixer::new(48000);
    for (i, music) in score.into_iter().enumerate() {
        control.play(Player { id: i as u32, ..Default::default() }, Source::ogg(music, true, 101.).unwrap()).unwrap();
    }
    let mut reference = Offline::new(m);
    reference.advance(4800);
    // The first eight output frames still interpolate pre-recovery history.
    assert_eq!(&recovered.frames[8..], &reference.frames[8..]);
}

#[test]
fn filter_tail_decays_to_zero() {
    use crate::dsp::{Coeff, Filter};
    for coeff in [Coeff::low(48000, LowPass { cutoff_hz: 960., ..Default::default() }), Coeff::shelf(48000, 5000., 0.1)]
    {
        let mut f = Filter::default();
        f.configure(coeff, 0);
        f.process([1.; 2]);
        for _ in 0..48000 {
            assert!(!f.process([0.; 2])[0].is_subnormal());
        }
        assert_eq!(f.process([0.; 2]), [0.; 2]);
    }
}

#[test]
fn pause_and_resume_fade_over_one_godot_mix_block() {
    let (mut c, mut m) = Mixer::new(48000);
    let playback = c.play(Player::default(), constant()).unwrap();
    m.mix(&mut [[0.; 2]; 512]);
    let mut block = [[0.; 2]; 768];
    for paused in [true, false] {
        c.pause(0, paused).unwrap();
        // A callback boundary partway through a fade must not restart it.
        m.mix(&mut block[..277]);
        m.mix(&mut block[277..]);
        for (i, &frame) in block.iter().enumerate() {
            let t = i.min(512) as f32 / 512.;
            let amplitude = if paused { 0.5 * (1. - t) } else { 0.5 * t };
            assert_eq!(frame, [amplitude, -amplitude], "paused {paused}, frame {i}");
        }
        let frames = if paused { 1024. } else { 1792. };
        assert_eq!(playback.position(), Some(frames / 48000.));
    }
}

#[test]
fn vorbis_restarts_at_eof_and_wraps_the_transport() {
    scores().into_iter().for_each(restart_and_wrap);
}
fn restart_and_wrap(score: Vec<Music>) {
    let (mut c, m) = Mixer::new(24000);
    let mut out = Offline::new(m);
    let playback = c.play(Player::default(), Source::ogg(score[0].clone(), true, 191.).unwrap()).unwrap();
    assert_eq!(playback.duration(), 192.);
    out.advance(24000 * 3);
    assert_eq!(playback.position(), Some(2.));
    c.seek(0, 250.).unwrap();
    out.advance(2048);
    assert_eq!(playback.position(), Some(2048. / 24000.));
    let restarted = &out.frames[72000..];
    assert!(restarted.iter().flatten().any(|v| v.abs() > 1e-6));
    let render = |start| {
        let stems = Source::ogg_group(score.clone(), true, start).unwrap().recv().unwrap().unwrap();
        assert_eq!(stems.len(), 4);
        stems
            .into_iter()
            .map(|stem| {
                let (mut c, m) = Mixer::new(24000);
                let mut out = Offline::new(m);
                assert_eq!(stem.duration(), 192.);
                let handle = c.play(Player::default(), stem).unwrap();
                assert_eq!(handle.position(), Some(0.));
                out.advance(2048);
                assert_eq!(handle.position(), Some(2048. / 24000.));
                out.frames
            })
            .collect::<Vec<_>>()
    };
    let from_zero = render(0.);
    assert_eq!(from_zero[0], restarted);
    for start in [192., 193., 250.] {
        assert_eq!(render(start), from_zero);
    }
}

/// Bytes that are no music, or not all of it, and a file that is not there.
#[test]
fn damaged_music_is_a_fault() {
    let whole = std::fs::read("fixtures/low.ogg").unwrap();
    for length in [0, 3, 100, 5000, whole.len() / 2] {
        let cut = std::sync::Arc::new(whole[..length].to_vec());
        assert!(Source::ogg(cut.clone(), true, 0.).is_err(), "{length} bytes");
        assert!(Source::ogg_group(vec![cut.into()], true, 0.).unwrap().recv().unwrap().is_err(), "{length} bytes");
    }
    let fault = Source::ogg("nowhere.ogg", true, 0.).err().unwrap();
    assert_eq!(fault.file, "nowhere.ogg");
}

#[test]
fn open_air_impulse_decays_on_a_headset() {
    let (mut control, mut mixer) = Mixer::new(16000);
    let filter = LowPass { cutoff_hz: 20000., ..Default::default() };
    control.bus(1, Bus { filter: Some(filter), ..Default::default() }).unwrap();
    let mut samples = vec![[0.; 2]; 2048];
    samples[0] = [0.01; 2];
    control.play(Player { bus: 1, ..Default::default() }, Clip::generated(16000, samples).unwrap()).unwrap();
    let mut out = [[0.; 2]; 4096];
    mixer.mix(&mut out);
    assert!(out.iter().any(|frame| frame[0] > 0.001));
    assert!(out.iter().flatten().all(|s| s.abs() < 0.02));
    assert_eq!(out.last(), Some(&[0.; 2]));
}

#[test]
fn weather_and_spatial_filters_follow_the_output_rate() {
    for (stages, spatial) in
        [(1, None), (4, None), (0, Some(Spatial { position: Vec3::new(0., 0., -30.), ..Spatial::default() }))]
    {
        let (mut control, mut mixer) = Mixer::new(48000);
        if stages != 0 {
            let filter = LowPass { cutoff_hz: 20000., stages, ..Default::default() };
            control.bus(1, Bus { filter: Some(filter), ..Default::default() }).unwrap();
        }
        let player = Player { bus: 1, volume_db: -24., spatial, ..Default::default() };
        let voice = control.play(player, constant()).unwrap();
        for rate in [48000, 16000, 8000, 11025, 22050, 32000, 40000, 44100, 96000, 192000, 8000, 48000] {
            // Cpal::refresh transfers the live mixer, including its delay lines.
            mixer.rate = rate;
            let mut out = [[0.; 2]; 4096];
            mixer.mix(&mut out);
            assert!(voice.playing());
            assert!(out.iter().flatten().all(|s| s.abs() < 1.), "{rate} Hz, {stages} stages");
            assert!(out.last().unwrap()[0] > 0.001);
        }
    }
}
