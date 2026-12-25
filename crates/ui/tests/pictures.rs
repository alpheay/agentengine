//! Pictures of a theme in place of surfaces that are drawn, and texts that move.
mod common;

use agentengine_canvas::Draw;
use agentengine_core::{Color, Rect2, Vec2};
use agentengine_ui::*;
use common::stage;

fn theme(image: &str) -> Theme {
    let plate = Plate { at: [10., 20., 64., 60.], edge: [20., 20., 20., 24.], ..Plate::default() };
    let over = Plate { over: Some([200., 0.]), down: Some([300., 0.]), ..plate };
    let pictures = Pictures {
        image: image.into(),
        panel: Plate { out: [6.; 4], ..plate },
        title: Plate { at: [0., 100., 300., 100.], edge: [140., 8., 140., 8.], out: [0., 0., 0., 20.], ..plate },
        button: over,
        track: plate,
        fill: Plate { out: [-4.; 4], ..plate },
        ..Pictures::default()
    };
    Theme { pictures, ..Theme::default() }
}

/// Each picture that was drawn: where, from where, and its colour.
fn images(canvas: &agentengine_canvas::Canvas) -> Vec<(Rect2, Rect2, Color)> {
    let picture = |draw: &Draw| match draw {
        Draw::Image { image, rect, source, tint, .. } if &*image.path == "skin.webp" => {
            Some((*rect, (*source)?, *tint))
        }
        _ => None,
    };
    canvas.commands.iter().filter_map(picture).collect()
}
fn around(rects: impl Iterator<Item = Rect2>) -> Rect2 {
    rects.reduce(|all, one| all.merge(one)).expect("there is one")
}

#[test]
fn without_an_image_nothing_changes() {
    let page = |ui: &mut Ui| {
        ui.anchor(Anchor::Center).id("page").panel(|ui| {
            ui.banner("A banner is a heading");
            let _ = ui.button("Go");
            ui.progress("Life", 0.5);
        });
    };
    let (mut plain, mut named) = (stage(), stage());
    named.ui.set_theme(theme(""));
    plain.frame(page);
    named.frame(page);
    assert_eq!(plain.canvas, named.canvas);
    assert!(images(&plain.canvas).is_empty());
}

#[test]
fn a_picture_fills_its_widget_and_keeps_its_corners() {
    let mut stage = stage();
    stage.ui.set_theme(theme("skin.webp"));
    let page = |ui: &mut Ui| {
        ui.anchor(Anchor::Center).width(200).height(50);
        let _ = ui.button("Go");
    };
    stage.frame(page);
    let (all, rect) = (images(&stage.canvas), stage.ui.get("go").unwrap().rect);
    assert_eq!(all.len(), 9);
    // Together they are as large as the button, without a gap and without covering each other.
    assert_eq!(around(all.iter().map(|one| one.0)), rect);
    let area = |rect: Rect2| rect.size.x * rect.size.y;
    assert!((all.iter().map(|one| area(one.0)).sum::<f32>() - area(rect)).abs() < 0.01);
    assert_eq!(around(all.iter().map(|one| one.1)), Rect2::new(Vec2::new(10., 20.), Vec2::new(64., 60.)));
    // Two pixels of the image are one of the interface, and only the middle is stretched.
    assert_eq!((all[0].0.size, all[0].1.size), (Vec2::splat(10.), Vec2::splat(20.)));
    assert_eq!((all[4].0.size, all[4].1.size), (Vec2::new(180., 28.), Vec2::new(24., 16.)));

    // The other looks fade in over it, and the pressed one ends the light.
    stage.point("go");
    stage.wait(0.5, page);
    let from = |all: &[(Rect2, Rect2, Color)]| all.iter().map(|one| one.1.position.x).collect::<Vec<_>>();
    let all = images(&stage.canvas);
    assert_eq!((all.len(), from(&all)[9]), (18, 200.));
    stage.left(true);
    stage.wait(0.5, page);
    let all = images(&stage.canvas);
    assert_eq!((all.len(), from(&all)[9], all[9].2.a), (18, 300., 1.));
}

#[test]
fn something_small_has_small_corners_and_a_bar_only_its_part() {
    let mut stage = stage();
    stage.ui.set_theme(theme("skin.webp"));
    let mut part = 0.02;
    let page = |ui: &mut Ui, part: f64| {
        ui.anchor(Anchor::Center).width(200).height(16);
        ui.color(Tone::Bad).progress("Life", part);
    };
    for _ in 0..2 {
        stage.frame(|ui| page(ui, part));
        let all = images(&stage.canvas);
        let (well, fill) = all.split_at(9.min(all.len()).min(all.iter().filter(|one| one.2 == Color::ONE).count()));
        let (well, fill) = (around(well.iter().map(|one| one.0)), around(fill.iter().map(|one| one.0)));
        assert_eq!(well, stage.ui.get("life").unwrap().rect);
        assert_eq!(fill.position, well.position + Vec2::splat(2.));
        assert!((fill.size.x - 196. * part as f32).abs() < 0.01 && fill.size.y == 12., "{fill:?}");
        part = 0.6;
    }
}

#[test]
fn a_dialog_has_its_ribbon_over_its_edge() {
    let mut stage = stage();
    stage.ui.set_theme(theme("skin.webp"));
    let mut open = true;
    stage.frame(|ui| {
        ui.modal("Shop", &mut open, |ui| {
            let _ = ui.button("Buy");
        });
    });
    let all = images(&stage.canvas);
    let of = |y: f32| around(all.iter().filter(|one| (one.1.position.y >= 100.) == (y >= 100.)).map(|one| one.0));
    let (panel, title) = (of(20.), of(100.));
    assert!(title.position.y < panel.position.y && title.end().y > panel.position.y, "{title:?} {panel:?}");
    assert!((title.get_center().x - panel.get_center().x).abs() < 1.);
    assert!(stage.ui.problems().is_empty(), "{:?}", stage.ui.problems());
}

/// What is said letter by letter has its place and its whole text from the beginning.
#[test]
fn letters_come_one_after_the_other_and_nothing_moves_for_them() {
    let runs = |sway: bool| {
        let last = Run::new("a cat in a hat, and that was that").color(Tone::Bad);
        [Run::new("Once upon a time there was "), if sway { last.waves() } else { last }]
    };
    let mut stage = stage();
    let mut say = |count: Option<f64>, sway: bool| {
        stage.frame(|ui| {
            if let Some(count) = count {
                ui.letters(count);
            }
            ui.width(200).id("line").rich(&runs(sway));
        });
        let texts = stage.canvas.commands.iter().filter_map(|draw| match draw {
            Draw::Text { text, position: at, color, .. } => {
                Some((stage.canvas.strings[text.clone()].to_owned(), *at, color.a))
            }
            _ => None,
        });
        (texts.collect::<Vec<_>>(), stage.ui.get("line").unwrap())
    };
    let (all, whole) = say(None, false);
    let (some, part) = say(Some(7.25), false);
    assert_eq!((part.rect, &part.text), (whole.rect, &whole.text));
    let letters: String = some.iter().map(|(text, ..)| text.trim()).collect();
    assert_eq!(letters, "Onceupo", "{some:?}");
    assert_eq!(some.last().unwrap().2, 0.25, "the last one is on its way");
    assert_eq!((&some[0], &say(Some(99.), false).0), (&all[0], &all));
    // Words that wave are drawn letter by letter, and each goes up and down.
    let (waving, _) = say(None, true);
    let heights: Vec<f32> = waving.iter().filter(|(text, ..)| text == "a").map(|(_, at, _)| at.y).collect();
    assert!(heights.len() == 9 && heights[1] != heights[2], "{waving:?}");
}

/// The colour of a ribbon is in its picture, so it is judged only when the theme tells it.
#[test]
fn a_ribbon_is_judged_by_the_colour_that_the_theme_has_for_it() {
    let mut own = theme("ui.webp");
    own.colors.accent = Color::hex(0xf0f0f0ff);
    own.colors.on_accent = Color::WHITE;
    let mut told = |color: Option<Color>| {
        own.pictures.title.color = color;
        let mut stage = stage();
        stage.ui.set_theme(own.clone());
        stage.frame(|ui| ui.panel(|ui| ui.banner("Shop")));
        stage.ui.problems().iter().filter(|one| one.kind == ProblemKind::Contrast).count()
    };
    assert_eq!([None, Some(Color::hex(0x701818ff)), Some(Color::hex(0xe0e0e0ff))].map(&mut told), [0, 0, 1]);
}

/// Dark words on parchment, as in a book. Over the picture of the game they are light, and what is marked stays pale.
#[test]
fn a_theme_with_a_light_page_can_be_read_on_the_picture_and_where_it_is_marked() {
    let mut stage = stage();
    let mut book = Theme::default();
    book.colors.surface = Color::hex(0xfbe8c4ff);
    book.colors.raised = Color::hex(0x98602dff);
    book.colors.text = Color::hex(0x4b2f18ff);
    book.colors.muted = Color::hex(0x7d5b38ff);
    book.colors.accent = Color::hex(0x47721fff);
    book.colors.on_accent = Color::hex(0xfff8e6ff);
    stage.ui.set_theme(book);
    for _ in 0..40 {
        stage.frame(|ui| {
            ui.hud(|ui| {
                ui.label("Ask the miller");
                ui.caption("since Tuesday");
                ui.color(Tone::Accent).label("Noon");
            });
            ui.anchor(Anchor::Center).panel(|ui| {
                let _ = ui.quiet().autofocus().clickable("Yes", |ui| ui.rich(&[Run::new("Yes, please")]));
                let _ = ui.quiet().button("No");
            });
        });
    }
    let problems = stage.ui.problems();
    assert!(problems.is_empty(), "{problems:?}");
}
