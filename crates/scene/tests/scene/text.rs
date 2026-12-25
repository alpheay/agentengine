use super::*;
use agentengine_scene::{line_of_text, notes_of_text, put_text, read_text};

const TUNE: &str = r##"# How it feels.

gravity = 36
# Metres per second,
# on flat ground.
run = 6.6     # Not too fast.
paint = "#ff8800"
[dash]        # A leap.
ticks = 9
size = [[0, 0.2], [1, 0]]  # A curve.
[[wave]]
count = 3
[[wave]]
count = 5     # The last.
who = { name = "moth", at = [1, 2] }
"##;

#[test]
fn one_value_of_a_text_changes_and_the_rest_stays() {
    let one = |path: &str, value: Value, old: &str, new: &str| {
        let steps: Vec<&str> = path.split('/').collect();
        let (text, line) = put_text(TUNE, &steps, &value).unwrap();
        assert_eq!(text, TUNE.replacen(old, new, 1), "{path}");
        let expected = TUNE[..TUNE.find(old).unwrap()].matches('\n').count() as u32 + 1;
        assert_eq!(line, expected, "{path}");
        let back = steps.iter().try_fold(read_text(&text).unwrap(), |value, step| {
            step.parse::<usize>().ok().and_then(|i| value.get(i).cloned()).or_else(|| value.get(*step).cloned())
        });
        assert!(back.is_some(), "{path}");
    };
    one("run", json!(7.25), "6.6 ", "7.25 ");
    one("gravity", json!(30.0), "36", "30");
    one("paint", json!([0.0, 0.0, 1.0, 1.0]), "#ff8800", "#0000ff");
    one("dash/ticks", json!(12), "ticks = 9", "ticks = 12");
    one("dash/size/1/1", json!(0.5), "[1, 0]", "[1, 0.5]");
    one("wave/1/count", json!(6), "5 ", "6 ");
    one("wave/1/who/at/0", json!(1.5), "[1, 2]", "[1.5, 2]");
    let (text, line) = put_text(TUNE, &["dash", "rest"], &json!(18)).unwrap();
    assert!(text.contains("# A curve.\nrest = 18\n"), "{text}");
    assert_eq!(line, 11);
    assert!(put_text(TUNE, &["run", "fast"], &json!(1)).is_err());
    assert!(put_text(TUNE, &["wave", "7", "count"], &json!(1)).is_err());
    assert_eq!(line_of_text(TUNE, &["nothing"]), 0);
}

#[test]
fn comments_say_what_a_value_is() {
    let notes = notes_of_text(TUNE);
    let of = |path: &str| notes.iter().find(|(own, _)| own == path).map(|(_, note)| note.as_str());
    assert_eq!(of("run"), Some("Metres per second, on flat ground. Not too fast."));
    // What stands above an empty line is about the file.
    assert_eq!(of("gravity"), None);
    assert_eq!(of("dash"), Some("A leap."));
    assert_eq!(of("dash/size"), Some("A curve."));
    assert_eq!(of("wave/1/count"), Some("The last."));
}
