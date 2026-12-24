//! Editing a text: cursor, selection, undo. It knows nothing of widgets, so it can be tested alone.
use crate::text::boundaries;
use agentengine_core::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Op {
    Insert(String),
    /// Move the cursor. With `true` the selection grows.
    Move(Step, bool),
    /// Remove the selection, or from the cursor to there.
    Remove(Step),
    /// The pointer at a byte. With `true` the selection grows.
    Point(usize, bool),
    Word(usize),
    All,
    Copy,
    Cut,
    Undo,
    Redo,
    Compose(String),
    /// The whole text at once.
    Replace(String),
}

/// One line on the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    /// Byte offsets where the cursor can stand, and how far they are from the left.
    pub stops: Vec<(u32, f32)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Edit {
    pub cursor: usize,
    /// The other end of the selection.
    pub anchor: usize,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    /// The last change was typing, so the next letter belongs to the same step of undo.
    typing: bool,
    pub compose: String,
    /// What a number field shows until it is a number.
    pub draft: Option<String>,
    /// How the text was laid out in the last picture.
    pub rows: Vec<Row>,
    pub row_height: f32,
    /// Of what `rows` were made.
    pub made_of: u64,
    pub scroll: Vec2,
    /// Where the cursor wants to be when it moves through shorter lines.
    goal: Option<f32>,
    /// When something last happened. The cursor is visible right after it.
    pub since: f64,
}

/// What an operation did.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Done {
    pub changed: bool,
    pub clipboard: Option<String>,
}

const STEPS_OF_UNDO: usize = 100;

fn previous(text: &str, at: usize) -> usize {
    boundaries(&text[..at]).last().unwrap_or(0)
}
fn following(text: &str, at: usize) -> usize {
    boundaries(&text[at..]).nth(1).map_or(text.len(), |next| at + next)
}
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Edit {
    /// With the cursor at the end, wherever that is.
    pub fn at_end() -> Self {
        Self { cursor: usize::MAX, anchor: usize::MAX, ..Self::default() }
    }

    pub fn selection(&self) -> std::ops::Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    /// The text may have been changed by the program.
    pub fn fit(&mut self, text: &str) {
        self.cursor = text.floor_char_boundary(self.cursor.min(text.len()));
        self.anchor = text.floor_char_boundary(self.anchor.min(text.len()));
    }

    /// Do it. `accept` sees the whole text that would result, and can refuse it.
    pub fn apply(&mut self, text: &mut String, op: Op, multiline: bool, accept: &dyn Fn(&str) -> bool) -> Done {
        self.fit(text);
        let mut done = Done::default();
        let typing = matches!(op, Op::Insert(_));
        if !matches!(op, Op::Move(Step::Up | Step::Down, _)) {
            self.goal = None;
        }
        match op {
            Op::Insert(new) => {
                self.compose.clear();
                let clean: String = new
                    .chars()
                    .filter_map(|c| match c {
                        '\n' if multiline => Some('\n'),
                        '\n' | '\t' => Some(' '),
                        c => (!c.is_control()).then_some(c),
                    })
                    .collect();
                if !clean.is_empty() {
                    let merge = self.typing && self.selection().is_empty() && !clean.contains(char::is_whitespace);
                    done.changed = self.replace(text, self.selection(), &clean, merge, accept);
                }
            }
            Op::Remove(step) => {
                let range = if self.selection().is_empty() {
                    let to = self.target(text, step);
                    self.cursor.min(to)..self.cursor.max(to)
                } else {
                    self.selection()
                };
                done.changed = !range.is_empty() && self.replace(text, range, "", false, accept);
            }
            Op::Move(step, select) => {
                // Without Shift the cursor first goes to the end of the selection.
                let selected = self.selection();
                self.cursor = match step {
                    Step::Left if !select && !selected.is_empty() => selected.start,
                    Step::Right if !select && !selected.is_empty() => selected.end,
                    step => self.target(text, step),
                };
                if !select {
                    self.anchor = self.cursor;
                }
            }
            Op::Point(at, select) => {
                self.cursor = text.floor_char_boundary(at.min(text.len()));
                if !select {
                    self.anchor = self.cursor;
                }
            }
            Op::Word(at) => {
                let at = text.floor_char_boundary(at.min(text.len()));
                self.anchor =
                    text[..at].char_indices().rev().take_while(|(_, c)| is_word(*c)).last().map_or(at, |(i, _)| i);
                self.cursor = text[at..].char_indices().find(|(_, c)| !is_word(*c)).map_or(text.len(), |(i, _)| at + i);
            }
            Op::All => {
                self.anchor = 0;
                self.cursor = text.len();
            }
            Op::Copy | Op::Cut => {
                let range = self.selection();
                if !range.is_empty() {
                    done.clipboard = Some(text[range.clone()].to_owned());
                    done.changed = op == Op::Cut && self.replace(text, range, "", false, accept);
                }
            }
            Op::Undo => done.changed = self.travel(text, true),
            Op::Redo => done.changed = self.travel(text, false),
            Op::Compose(new) => self.compose = new,
            Op::Replace(new) => done.changed = *text != new && self.replace(text, 0..text.len(), &new, false, accept),
        }
        self.typing = typing;
        done
    }

    fn replace(
        &mut self,
        text: &mut String,
        range: std::ops::Range<usize>,
        new: &str,
        merge: bool,
        accept: &dyn Fn(&str) -> bool,
    ) -> bool {
        let mut result = text.clone();
        result.replace_range(range.clone(), new);
        if !accept(&result) {
            return false;
        }
        let before = std::mem::replace(text, result);
        if !merge {
            if self.undo.len() == STEPS_OF_UNDO {
                self.undo.remove(0);
            }
            self.undo.push((before, self.cursor));
        }
        self.redo.clear();
        self.cursor = range.start + new.len();
        self.anchor = self.cursor;
        true
    }

    fn travel(&mut self, text: &mut String, back: bool) -> bool {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some((before, cursor)) = from.pop() else { return false };
        to.push((std::mem::replace(text, before), self.cursor));
        self.cursor = cursor;
        self.anchor = cursor;
        self.fit(text);
        true
    }

    fn row(&self) -> usize {
        self.rows
            .iter()
            .rposition(|row| row.stops.first().is_some_and(|(start, _)| *start as usize <= self.cursor))
            .unwrap_or(0)
    }
    /// Whether the cursor can still move through the lines.
    pub fn has_row(&self, down: bool) -> bool {
        if down { self.row() + 1 < self.rows.len() } else { self.row() > 0 }
    }

    fn target(&mut self, text: &str, step: Step) -> usize {
        let at = self.cursor;
        match step {
            Step::Left => previous(text, at),
            Step::Right => following(text, at),
            Step::Top => 0,
            Step::Bottom => text.len(),
            Step::WordLeft => {
                let word = text[..at].trim_end_matches(|c| !is_word(c));
                word.trim_end_matches(is_word).len()
            }
            Step::WordRight => {
                let rest = text[at..].trim_start_matches(|c| !is_word(c));
                text.len() - rest.trim_start_matches(is_word).len()
            }
            Step::LineStart => text[..at].rfind('\n').map_or(0, |i| i + 1),
            Step::LineEnd => text[at..].find('\n').map_or(text.len(), |i| at + i),
            Step::Up | Step::Down => {
                let row = self.row();
                let down = step == Step::Down;
                if !self.has_row(down) {
                    return if down { text.len() } else { 0 };
                }
                let x = self.goal.unwrap_or_else(|| self.place(at).x);
                self.goal = Some(x);
                let to = if down { row + 1 } else { row - 1 };
                text.floor_char_boundary(self.nearest(to, x).min(text.len()))
            }
        }
    }

    fn nearest(&self, row: usize, x: f32) -> usize {
        let Some(row) = self.rows.get(row) else { return 0 };
        let far = |stop: &&(u32, f32)| (stop.1 - x).abs();
        row.stops.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(0, |(at, _)| *at as usize)
    }

    /// The byte at a point, from the corner of the text.
    pub fn at(&self, point: Vec2) -> usize {
        let row = (point.y / self.row_height.max(1.)).max(0.) as usize;
        self.nearest(row.min(self.rows.len().saturating_sub(1)), point.x)
    }

    /// Where a byte is, from the corner of the text.
    pub fn place(&self, at: usize) -> Vec2 {
        let row = self
            .rows
            .iter()
            .rposition(|row| row.stops.first().is_some_and(|(start, _)| *start as usize <= at))
            .unwrap_or(0);
        let x = self
            .rows
            .get(row)
            .map_or(0., |row| row.stops.iter().rev().find(|(stop, _)| *stop as usize <= at).map_or(0., |(_, x)| *x));
        Vec2::new(x, row as f32 * self.row_height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, ops: impl IntoIterator<Item = Op>) -> (String, Edit) {
        let mut text = text.to_owned();
        let mut edit = Edit { cursor: text.len(), anchor: text.len(), ..Edit::default() };
        for op in ops {
            edit.apply(&mut text, op, false, &|_| true);
        }
        (text, edit)
    }
    fn insert(text: &str) -> Op {
        Op::Insert(text.into())
    }

    #[test]
    fn typing_is_one_step_of_undo_until_a_space() {
        let typed = [insert("a"), insert("b"), insert(" "), insert("c")];
        let (text, _) = run("", typed.clone());
        assert_eq!(text, "ab c");
        let (text, _) = run("", typed.clone().into_iter().chain([Op::Undo]));
        assert_eq!(text, "ab");
        let (text, _) = run("", typed.into_iter().chain([Op::Undo, Op::Undo, Op::Redo]));
        assert_eq!(text, "ab");
    }

    #[test]
    fn a_selection_is_replaced_and_copied() {
        let select = Op::Move(Step::WordLeft, true);
        let (text, edit) = run("one two", [select.clone(), insert("three")]);
        assert_eq!((text.as_str(), edit.cursor), ("one three", 9));
        let mut text = "one two".to_owned();
        let mut edit = Edit { cursor: 7, anchor: 7, ..Edit::default() };
        edit.apply(&mut text, select, false, &|_| true);
        let done = edit.apply(&mut text, Op::Cut, false, &|_| true);
        assert_eq!((done.clipboard.as_deref(), text.as_str()), (Some("two"), "one "));
    }

    #[test]
    fn the_cursor_never_stops_inside_a_letter() {
        let (text, _) = run("e\u{301}👩‍🚀", [Op::Remove(Step::Left)]);
        assert_eq!(text, "e\u{301}");
        let (text, _) = run("e\u{301}", [Op::Remove(Step::Left)]);
        assert_eq!(text, "");
        // The program has replaced the text while the cursor was in it.
        let mut edit = Edit { cursor: 5, anchor: 1, ..Edit::default() };
        let mut text = "é".to_owned();
        edit.apply(&mut text, insert("x"), false, &|_| true);
        assert_eq!(text, "x");
    }

    #[test]
    fn lines_and_controls_are_cleaned_and_a_refusal_changes_nothing() {
        let (text, _) = run("", [insert("a\nb\u{7}")]);
        assert_eq!(text, "a b");
        let mut text = "12".to_owned();
        let mut edit = Edit { cursor: 2, anchor: 2, ..Edit::default() };
        let digits = |text: &str| text.chars().all(|c| c.is_ascii_digit());
        assert!(!edit.apply(&mut text, insert("x"), false, &digits).changed);
        assert_eq!((text.as_str(), edit.cursor), ("12", 2));
    }

    #[test]
    fn moving_through_lines_keeps_the_column() {
        let row = |from: u32, count: u32| Row { stops: (0..=count).map(|i| (from + i, i as f32 * 10.)).collect() };
        // "abcd\nx\nabcd"
        let mut text = "abcd\nx\nabcd".to_owned();
        let mut edit = Edit {
            cursor: 3,
            anchor: 3,
            rows: vec![row(0, 4), row(5, 1), row(7, 4)],
            row_height: 20.,
            ..Edit::default()
        };
        for expected in [6, 10] {
            edit.apply(&mut text, Op::Move(Step::Down, false), true, &|_| true);
            assert_eq!(edit.cursor, expected);
        }
        assert_eq!(edit.at(Vec2::new(12., 25.)), 6);
        assert_eq!(edit.place(8), Vec2::new(10., 40.));
    }
}
