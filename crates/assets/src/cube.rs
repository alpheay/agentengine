//! Tables of colors, from the `.cube` files of grading programs.
use crate::numbers::Numbers;
use agentengine_core::{Fault, Result};

/// Colors along a side. 17, 33 and 65 are usual.
const MOST: usize = 65;

/// Numbers of the shape blue, green, red, 3. Red runs fastest, as in the file.
pub(crate) fn cook(bytes: &[u8]) -> Result<Numbers> {
    let text = std::str::from_utf8(bytes).map_err(|_| Fault::new("the text is not UTF-8").fix("save it as UTF-8"))?;
    let (mut size, mut colors) = (None, Vec::new());
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let bad = |cause: String, fix: &str| Err(Fault::new(cause).at("", i as u32 + 1).fix(fix));
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let numbers = |text: &str| -> Option<Vec<f32>> {
            text.split_whitespace().map(|n| n.parse().ok().filter(|n: &f32| n.is_finite())).collect()
        };
        match word {
            "" | "TITLE" => {}
            _ if word.starts_with('#') => {}
            "LUT_3D_SIZE" => match rest.trim().parse::<usize>() {
                _ if size.is_some() => return bad("a second `LUT_3D_SIZE`".into(), "keep one table in each file"),
                Ok(side) if (2..=MOST).contains(&side) => size = Some(side),
                _ => {
                    let cause = format!("a table of `{}` colors along each side", rest.trim());
                    return bad(cause, "export it with 17, 33 or 65");
                }
            },
            "LUT_1D_SIZE" => {
                let fix = "export a 3D table, which can hold the same";
                return bad("a 1D table, which only bends red, green and blue each by itself".into(), fix);
            }
            // The picture has every color from 0 to 1, and `tone = "log"` brings more light into that.
            "DOMAIN_MIN" | "DOMAIN_MAX" | "LUT_3D_INPUT_RANGE" => {
                let wanted: &[f32] = match word {
                    "DOMAIN_MIN" => &[0.; 3],
                    "DOMAIN_MAX" => &[1.; 3],
                    _ => &[0., 1.],
                };
                if numbers(rest).as_deref() != Some(wanted) {
                    let fix =
                        "export it for colors from 0 to 1. One for light above white takes ACEScct, see `Tone::Log`";
                    return bad(format!("`{line}`: a table for other numbers than 0 to 1"), fix);
                }
            }
            _ if word.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                let fix =
                    "`LUT_3D_SIZE`, `TITLE`, `DOMAIN_MIN` and `DOMAIN_MAX` are known. Export it as a plain `.cube`";
                return bad(format!("nobody knows what `{word}` means"), fix);
            }
            _ => match (numbers(line).as_deref(), size) {
                (Some(&[r, g, b]), Some(size)) if colors.len() < 3 * size * size * size => colors.extend([r, g, b]),
                (Some([_, _, _]), Some(size)) => {
                    let cause = format!("more than the {} colors of a table with {size} along each side", size.pow(3));
                    return bad(cause, "export it again");
                }
                (Some([_, _, _]), None) => {
                    return bad("a color before `LUT_3D_SIZE`".into(), "write `LUT_3D_SIZE 33` before the colors");
                }
                _ => {
                    return bad(format!("`{line}` is no color"), "write three numbers in each line, such as `0 0.5 1`");
                }
            },
        }
    }
    let Some(size) = size else {
        return Err(Fault::new("no `LUT_3D_SIZE`, so this is no table of colors").fix("export a 3D table as `.cube`"));
    };
    if colors.len() != 3 * size.pow(3) {
        let cause = format!("{} colors instead of {}, {size} along each side", colors.len() / 3, size.pow(3));
        return Err(Fault::new(cause).fix("the file ends too early: export or copy it again"));
    }
    Numbers::of(vec![size, size, size, 3], colors)
}

#[test]
fn a_table_is_read_strictly() {
    let whole = "# made here\nTITLE \"half red\"\nLUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1.0 1 1\n\n\
                 0 0 0\n0.5 0 0\n0 1 0\n0.5 1 0\r\n0 0 1\n5e-1 0 1\n0 1 1\n0.5 1 1\n";
    let table = cook(whole.as_bytes()).unwrap();
    assert_eq!(table.shape, [2, 2, 2, 3]);
    // The second is the reddest without green and blue, the third the greenest.
    assert_eq!(table.floats().unwrap()[3..9], [0.5, 0., 0., 0., 1., 0.]);
    for (from, to, line, cause) in [
        ("LUT_3D_SIZE 2", "LUT_3D_SIZE 99", 3, "`99`"),
        ("LUT_3D_SIZE 2", "LUT_3D_SIZE 3", 0, "8 colors instead of 27"),
        ("LUT_3D_SIZE 2", "LUT_1D_SIZE 8", 3, "1D"),
        ("LUT_3D_SIZE 2", "", 7, "before `LUT_3D_SIZE`"),
        ("DOMAIN_MAX 1.0 1 1", "DOMAIN_MAX 4 4 4", 5, "0 to 1"),
        ("TITLE", "TILTE", 2, "`TILTE`"),
        ("0 1 0", "0 1", 9, "no color"),
        ("0 1 0", "0 nan 0", 9, "no color"),
        ("0 0 1\n", "0 0 1\n0 0 1\n", 15, "more than the 8"),
    ] {
        let fault = cook(whole.replacen(from, to, 1).as_bytes()).unwrap_err();
        assert!(fault.line == line && fault.cause.contains(cause) && !fault.fix.is_empty(), "{to}: {fault:?}");
    }
    assert!(cook(b"\xff\xfe").is_err() && cook(b"").is_err());
}
