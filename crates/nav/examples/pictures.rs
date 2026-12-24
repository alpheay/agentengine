//! Pictures of a mesh, of paths and of crowds, to look at: `cargo run --example pictures -p agentengine-nav [folder]`.
mod common;

use agentengine_core::{Color, Result};
use agentengine_nav::*;
use common::*;

fn main() -> Result<()> {
    let areas = [("water".to_owned(), 6.), ("mud".to_owned(), 3.)].into();
    let mut mesh = NavMesh::build(NavSettings { areas, ..NavSettings::default() }, village())?;
    mesh.put_link("jump", Link::new(v(38., 3., 8.), v(38., 0., 11.)).one_way())?;
    let mut overlay = mesh.overlay();
    for (from, to) in [
        (v(6., 0., 6.), v(45., 0., 45.)),
        (v(14., 0., 12.), v(47.5, 3., 7.)),
        (v(2., 0., 48.), v(33., 0., 13.)),
        (v(47., 3., 7.), v(36., 0., 14.)),
        (v(30., 0., 28.), v(30., 0., 12.)),
    ] {
        if let Some(fault) = mesh.explain(from, to) {
            println!("{fault}");
        }
        path(&mut overlay, mesh.path(from, to).unwrap_or_default().points(), Color::new(0.4, 1., 0.5, 1.));
    }
    println!("{} polygons in {} tiles", mesh.polygon_count(), mesh.tile_count());
    save("mesh-above", &draw(&overlay, View::Above, 1400))?;
    save("mesh-slanted", &draw(&overlay, View::Slanted, 1400))
}
