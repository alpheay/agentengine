//! Steady-state wall time for a mixed 2,000-command frame, excluding uploads.
use agentengine_canvas::*;
use agentengine_core::{Rect2, Result, Transform2D, Vec2};
use std::{hint::black_box, path::Path, time::Instant};

fn record(c: &mut Canvas, font: Font, labels: &[String]) {
    c.clear();
    let style = StyleBox {
        radius: [4.; 4],
        border_width: [1.; 4],
        corner_detail: 4,
        anti_aliasing_size: 0.65,
        ..Default::default()
    };
    for i in 0..400 {
        let a = Vec2::new((i % 20 * 80) as f32, (i / 20 * 45) as f32);
        let b = a + Vec2::new(70., 36.);
        let r = Rect2 { position: a, size: b - a };
        c.draw_style_box(&style, r);
        c.draw_line(a, b, WHITE, 1.5, true);
        c.draw_rect(r, WHITE, true, -1., false);
        c.draw_polyline(&[a, a + Vec2::new(18., 6.), b], WHITE, 1., true);
        if let Some(text) = labels.get(i) {
            c.draw_string(font, a, text, Align::Left, -1., 16, WHITE);
        }
    }
}

fn main() -> Result<()> {
    let mut fonts = Fonts::new()?;
    let face = fonts.load(Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/inter.ttf"), 0)?;
    let labels: Vec<_> = (0..400).map(|i| format!("Fleet {i:03} / {} km to station", i * 23)).collect();
    let full = measure(&mut fonts, face, &labels)?;
    let shapes = measure(&mut fonts, face, &[])?;
    println!("Text share of median frame time {:.1}%", 100. * (full - shapes) / full);
    Ok(())
}

fn measure(fonts: &mut Fonts, face: Font, labels: &[String]) -> Result<f64> {
    let mut c = Canvas::default();
    let mut t = Tessellator::default();
    let mut record_us = [0.; 300];
    let mut total_us = [0.; 300];
    record(&mut c, face, labels);
    let g = t.tessellate(&c, Transform2D::IDENTITY, Some(fonts))?;
    println!(
        "{} commands, {} vertices, {} indices, {} batches",
        c.commands.len(),
        g.vertices.len(),
        g.indices.len(),
        g.batches.len()
    );
    for page in &mut fonts.atlases {
        page.dirty.clear();
    }
    for i in 0..total_us.len() {
        let start = Instant::now();
        record(black_box(&mut c), face, labels);
        record_us[i] = start.elapsed().as_secs_f64() * 1e6;
        black_box(t.tessellate(&c, Transform2D::IDENTITY, Some(fonts))?);
        total_us[i] = start.elapsed().as_secs_f64() * 1e6;
    }
    assert!(fonts.atlases.iter().all(|p| p.dirty.is_empty()));
    total_us.sort_by(f64::total_cmp);
    record_us.sort_by(f64::total_cmp);
    println!(
        "300 warm frames in µs, median recording {:.1}, median combined {:.1}, p95 combined {:.1}",
        record_us[150], total_us[150], total_us[285]
    );
    Ok(total_us[150])
}
