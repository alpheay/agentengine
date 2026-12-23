//! File patterns: `*` is any part of one name, `**/` any folders or none.

pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    if let Some(rest) = pattern.strip_prefix("**/") {
        return matches(rest, path) || path.match_indices('/').any(|(at, _)| matches(rest, &path[at + 1..]));
    }
    let Some(first) = pattern.chars().next() else {
        return path.is_empty();
    };
    if first == '*' {
        let name = path.find('/').unwrap_or(path.len());
        return (0..=name).filter(|at| path.is_char_boundary(*at)).any(|at| matches(&pattern[1..], &path[at..]));
    }
    path.strip_prefix(first).is_some_and(|rest| matches(&pattern[first.len_utf8()..], rest))
}

#[test]
fn patterns() {
    for (pattern, path, expected) in [
        ("rock.png", "rock.png", true),
        ("rock.png", "items/rock.png", false),
        ("items/*.png", "items/rock.png", true),
        ("*.png", "items/rock.png", false),
        ("**/*.png", "rock.png", true),
        ("**/*.png", "a/b/rock.png", true),
        ("a/**/c.png", "a/c.png", true),
        ("a/**/c.png", "a/x/y/c.png", true),
        ("a/**/c.png", "b/x/c.png", false),
        ("works/*_run.qoa", "works/loom_run.qoa", true),
        ("works/*_run.qoa", "works/loom_batch.qoa", false),
        ("*", "", true),
    ] {
        assert_eq!(matches(pattern, path), expected, "{pattern} {path}");
    }
}
