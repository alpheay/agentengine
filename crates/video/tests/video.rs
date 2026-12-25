//! A video has as many pictures as it was given, for as long as they last.
#![cfg(unix)]
use agentengine_video::Writer;
use std::path::Path;

fn picture(size: [u32; 2], at: u32) -> Vec<u8> {
    let pixel = |i: u32| [(i % size[0] + at * 4) as u8, (i / size[0]) as u8, 90, 255];
    (0..size[0] * size[1]).flat_map(pixel).collect()
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;

    /// The content of the first box of this kind, looked for in all that contain it.
    fn find<'a>(mut from: &'a [u8], path: &[&[u8; 4]]) -> &'a [u8] {
        let Some((first, rest)) = path.split_first() else { return from };
        while from.len() >= 8 {
            let size = match u32::from_be_bytes(from[..4].try_into().unwrap()) as usize {
                1 => u64::from_be_bytes(from[8..16].try_into().unwrap()) as usize,
                0 => from.len(),
                size => size,
            };
            if &from[4..8] == *first {
                return find(&from[8..size], rest);
            }
            from = &from[size..];
        }
        panic!("no box {:?}", std::str::from_utf8(*first));
    }
    fn word(from: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(from[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_system_writes_what_it_was_given() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a video.mp4");
        std::fs::write(&file, "an old one").unwrap();
        let size = [322, 180];
        let mut video = Writer::new(&file, size, 60).unwrap();
        (0..90).for_each(|at| video.push(&picture(size, at)).unwrap());
        assert!(video.push(&[0; 12]).is_err());
        video.finish().unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let media = |path: &[&[u8; 4]]| find(&bytes, &[&[b"moov", b"trak", b"mdia"], path].concat());
        // The sizes of its samples are one for each picture.
        assert_eq!(word(media(&[b"minf", b"stbl", b"stsz"]), 8), 90);
        let head = media(&[b"mdhd"]);
        assert_eq!(f64::from(word(head, 16)) / f64::from(word(head, 12)), 1.5, "seconds");
        let kind = media(&[b"minf", b"stbl", b"stsd"]);
        assert_eq!(&kind[12..16], b"avc1");
        assert_eq!([word(kind, 40) >> 16, word(kind, 40) & 0xffff], size);
        // The index comes before the pictures, and nothing else is left in the folder.
        let at = |name: &[u8]| bytes.windows(4).position(|part| part == name).unwrap();
        assert!(at(b"moov") < at(b"mdat"));
        let left =
            || -> Vec<_> { std::fs::read_dir(folder.path()).unwrap().map(|one| one.unwrap().file_name()).collect() };
        assert_eq!(left(), ["a video.mp4"]);

        // One that is not finished leaves the old file alone.
        let mut other = Writer::new(&file, size, 60).unwrap();
        other.push(&picture(size, 0)).unwrap();
        drop(other);
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(left(), ["a video.mp4"]);
        assert!(Writer::new(&folder.path().join("no/such/folder.mp4"), size, 60).is_err());
        assert!(Writer::new(&file, [321, 180], 60).err().unwrap().fix.contains("even"));
    }
}

#[test]
fn ffmpeg_gets_the_same_pictures() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let program = |name: &str, text: &str| {
        let file = folder.path().join(name);
        std::fs::write(&file, format!("#!/bin/sh\n{text}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    };
    // The last argument is the file.
    let good = program("good", "echo \"$@\" >\"$0.args\"; for file; do :; done; cat >\"$file\"");
    let bad = program("bad", "echo 'first' >&2; echo 'Unknown encoder' >&2; exit 1");
    let (file, size) = (folder.path().join("b.mp4"), [16, 16]);
    let mut video = Writer::with_program(&file, size, 30, &good).unwrap();
    (0..3).for_each(|at| video.push(&picture(size, at)).unwrap());
    video.finish().unwrap();
    let wanted: Vec<u8> = (0..3).flat_map(|at| picture(size, at)).collect();
    assert_eq!(std::fs::read(&file).unwrap(), wanted);
    let args = std::fs::read_to_string(folder.path().join("good.args")).unwrap();
    assert!(args.contains("-video_size 16x16 -framerate 30 -i -"), "{args}");

    let mut video = Writer::with_program(&file, [512, 512], 30, &bad).unwrap();
    let one = picture([512, 512], 0);
    let failure = (0..20).find_map(|_| video.push(&one).err()).or_else(|| video.finish().err()).unwrap();
    assert!(failure.cause.contains("Unknown encoder"), "{failure}");
    assert_eq!(std::fs::read(&file).unwrap(), wanted, "the old file is still there");
    let none = Writer::with_program(&file, size, 30, Path::new("/no/such/ffmpeg")).err().unwrap();
    assert!(none.fix.contains("install ffmpeg"));
}
