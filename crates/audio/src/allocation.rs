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
        c.bus(2, Bus { filter: Some(Default::default()), ..Default::default() }).unwrap();
        COUNT.set(Some((0, 0)));
        mixer.mix(&mut samples);
        assert_eq!(COUNT.replace(None), Some((0, 0)), "callback {round}");
    }
}
