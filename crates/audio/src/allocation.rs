//! Count this test thread only. Decoder workers and concurrent tests may allocate.
use super::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
thread_local! {
    static COUNT:Cell<Option<(u64,u64)>>=const{Cell::new(None)};
}
struct Probe;
// SAFETY: The probe delegates unchanged allocation requests and matching
// pointer/layout pairs to System. Its TLS counters never allocate.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|c| c.set(c.get().map(|(a, d)| (a + 1, d))));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = COUNT.try_with(|c| c.set(c.get().map(|(a, d)| (a, d + 1))));
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Probe = Probe;

#[test]
fn callback_neither_allocates_nor_frees() {
    let (mut c, mut mixer) = Mixer::new(48000);
    let clip = Clip::generated(48000, vec![[0.25; 2]; 4096]).unwrap();
    let mut samples = [[0.; 2]; 480];
    let song = crate::tests::stem("low");
    let places = [Some(Reverb::CAVE), None, Some(Reverb::HALL), Some(Reverb::METAL_CORRIDOR)];
    let mut plays = Vec::new();
    for round in 0..300u32 {
        for id in 0..if round == 0 { 700 } else { 8 } {
            c.play(
                Player {
                    id: id + round % 3,
                    polyphony: 2,
                    spatial: (id % 2 == 0).then(Spatial::default),
                    bus: (id % 4) as usize,
                    ..Default::default()
                },
                clip.clone(),
            )
            .unwrap();
        }
        if round % 50 == 0 {
            // From a file and from memory in turns.
            let music = song[round as usize / 50 % 2].clone();
            c.play(Player { id: 1000, ..Default::default() }, Source::ogg(music, true, 0.).unwrap()).unwrap();
        }
        if round % 50 == 20 {
            c.seek(1000, 100.).unwrap();
        }
        if matches!(round % 50, 24 | 30) {
            c.pause(1000, round % 50 == 24).unwrap();
        }
        c.stop(round % 8).unwrap();
        c.listener(Default::default()).unwrap();
        let duck = Duck { by: 3, ..Duck::default() };
        c.bus(2, Bus { filter: Some(Default::default()), duck: [Some(duck), None], ..Default::default() }).unwrap();
        if round % 9 == 0 {
            c.room((round / 9) as usize % 2, places[round as usize / 27 % 4]).unwrap();
        }
        if round % 10 == 5 {
            let at = Some(Moment { id: 1000, seconds: f64::from(round) * 0.01 });
            let air = Air { wall: 0.2, rooms: [1., 0.5] };
            let player = Player { id: 2000 + round, at, air, glide: 0.1, bus: 3, ..Default::default() };
            plays.push(c.play(player, clip.clone()).unwrap());
            c.stop_at(&[2000 + round], at, 0.02).unwrap();
        }
        for play in &plays {
            play.set_air(Air { wall: (round % 7) as f32 / 7., rooms: [0.5, 1.] });
        }
        COUNT.set(Some((0, 0)));
        mixer.mix(&mut samples);
        assert_eq!(COUNT.replace(None), Some((0, 0)), "callback {round}");
    }
}
