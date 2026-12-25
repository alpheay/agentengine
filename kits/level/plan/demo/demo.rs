//! Somebody walks from the start to the end of one level after the other, and each comes from another number.
use crate::kit::doors;
use crate::kit::plan::{self, Dig, Plan};
use agentengine_game::nav::WalkerState;
use agentengine_game::prelude::*;
use agentengine_game::ui::Align;

#[derive(Clone, Reflect)]
pub struct Demo {
    pub world: World,
    pub physics: Physics,
    pub navigation: Navigation,
    pub seed: u64,
    /// How many levels the hero has crossed.
    pub crossed: u32,
}

#[derive(Clone, Reflect)]
pub enum Command {
    /// Another level by chance.
    Dig { seed: u64 },
    /// Any plan of your own.
    Build(Box<Plan>),
}

impl Game for Demo {
    const NAME: &str = "plan";
    type Command = Command;

    fn types(types: &mut Types) {
        crate::kit::types(types);
    }
    fn new(start: &mut Start) -> Result<Self> {
        let world = start.load("level/plan")?;
        let mut game = Self { world, physics: Physics::new(), navigation: Navigation::default(), seed: 5, crossed: 0 };
        game.begin();
        Ok(game)
    }

    fn step(&mut self, step: &mut Step<Command>) {
        for command in step.commands {
            match command {
                Command::Dig { seed } => self.dig(step, *seed),
                Command::Build(plan) => self.build(step, plan),
            }
        }
        doors::step(&mut self.world, step, &self.physics);
        step.navigate(&mut self.world, &mut self.navigation, &mut self.physics);
        step.physics(&mut self.world, &mut self.physics);
        let hero = self.world.find("hero").and_then(|hero| self.world.get::<Walker>(hero));
        if hero.is_some_and(|walker| walker.state == WalkerState::Arrived) {
            self.crossed += 1;
            self.dig(step, self.seed + 1);
        }
    }

    fn world(&self) -> Option<&World> {
        Some(&self.world)
    }
    fn world_mut(&mut self) -> Option<&mut World> {
        Some(&mut self.world)
    }
    fn controls(&self, input: &Controls, send: &mut Vec<Command>) {
        if input.pressed("space") {
            send.push(Command::Dig { seed: self.seed + 1 });
        }
    }
    fn ui(&self, ui: &mut Ui, _: &mut Vec<Command>) {
        // The text beside the level that it became.
        let plan = self.world.find("level").and_then(|level| self.world.get::<Plan>(level));
        ui.anchor(Anchor::TopRight).id("map").panel(|ui| {
            ui.label(format!("Level {}. Space for the next", self.seed));
            ui.gap(0).column(|ui| {
                for row in
                    plan.into_iter().flat_map(|plan| plan.maps()[0].lines().map(str::to_owned).collect::<Vec<_>>())
                {
                    ui.gap(0).height(12).row(|ui| {
                        for letter in row.chars() {
                            ui.width(10).text_size(11).text_align(Align::Center).label(letter.to_string());
                        }
                    });
                }
            });
        });
    }
}

impl Demo {
    /// The same dungeon with another number.
    fn dig(&mut self, step: &mut Step<Command>, seed: u64) {
        self.seed = seed;
        let Some(level) = self.world.find("level") else { return };
        let Some(now) = self.world.get::<Plan>(level).cloned() else { return };
        let random = now.random.clone().map(|dig| Dig { seed, ..dig });
        self.build(step, &Plan { set: "dungeon/set".into(), random, seed, legend: now.legend, ..Plan::default() });
    }

    fn build(&mut self, step: &mut Step<Command>, plan: &Plan) {
        if let Some(level) = self.world.find("level") {
            self.world.despawn(level);
        }
        if let Err(fault) = plan::build(&mut self.world, step, plan) {
            step.log(fault.to_string());
        }
        self.begin();
    }

    /// Put the hero at the start and send it to the end.
    fn begin(&mut self) {
        let [start, end] = ['@', 'X'].map(|letter| plan::find(&self.world, letter).first().map(|place| place.at));
        let Some(hero) = self.world.find("hero") else { return };
        if let Some(start) = start {
            self.world.insert(hero, Transform::at(start));
        }
        self.world.insert(hero, Walker { goal: end.map(Into::into), speed: 4.6, ..Walker::default() });
    }
}

#[cfg(test)]
fn plan(set: &str, rows: &str) -> Plan {
    Plan { set: set.into(), rows: rows.into(), ..Plan::default() }
}

#[cfg(test)]
fn built(plan: Plan) -> Result<Play<Demo>> {
    let mut play = Play::<Demo>::new(1)?;
    play.send(Command::Build(plan.into())).step(1);
    Ok(play)
}

/// The model of a wall and the sides to which it reaches if it is a corner.
#[cfg(test)]
fn wall(play: &Play<Demo>, name: &str) -> (String, [i32; 2], [i32; 2]) {
    let world = &play.game().world;
    let wall = world.find(&format!("level.{name}")).unwrap_or_else(|| panic!("there is no {name}"));
    let model = play.value(&format!("world/level.{name}/mesh/model/file")).unwrap();
    let model = model.as_str().unwrap().rsplit('/').next().unwrap().trim_end_matches(".glb").to_owned();
    let to = |way: Vec3| {
        let way = world.global(wall).basis * way;
        [way.x.round() as i32, way.z.round() as i32]
    };
    (model, to(Vec3::RIGHT), to(Vec3::FORWARD))
}

#[test]
fn walls_know_their_neighbours() -> Result<()> {
    let mut play = built(plan(
        "dungeon/set",
        "
#########
#...#...#
#...#...#
#.......#
#...#...#
#########
",
    ))?;
    play.check()?;
    // Right is +X and up in the map is -Z.
    let (right, left, up, down) = ([1, 0], [-1, 0], [0, -1], [0, 1]);
    assert_eq!(wall(&play, "wall-r1-c1"), ("wall-corner".into(), down, right));
    assert_eq!(wall(&play, "wall-r1-c9"), ("wall-corner".into(), left, down));
    assert_eq!(wall(&play, "wall-r6-c9"), ("wall-corner".into(), up, left));
    // Three arms: to both sides and to the front.
    assert_eq!(wall(&play, "wall-r1-c5"), ("wall-t".into(), left, down));
    assert_eq!(wall(&play, "wall-r6-c5"), ("wall-t".into(), right, up));
    // The one in the middle ends towards the gap.
    assert_eq!(wall(&play, "wall-r3-c5"), ("wall-end".into(), up, left));
    assert_eq!(wall(&play, "wall-r5-c5"), ("wall-end".into(), down, right));
    let cross = built(plan("dungeon/set", "#####\n#.#.#\n#####\n#.#.#\n#####"))?;
    assert_eq!(wall(&cross, "wall-r3-c3").0, "wall-cross");
    Ok(())
}

#[test]
fn walls_along_the_edges_of_rooms_have_corners_inside_and_outside() -> Result<()> {
    let mut play = built(plan(
        "base/set",
        "
######
#..###
#...+X
######
",
    ))?;
    play.check()?;
    let names: Vec<&str> = play.game().world.all::<Mesh>().filter_map(|(it, _)| play.game().world.name(it)).collect();
    let count = |part: &str| names.iter().filter(|name| name.starts_with(part)).count();
    // Three corners of the room, one that the room goes around, and the passage of the door has two walls.
    assert_eq!((count("level.corner-"), count("level.outer-")), (3, 1), "{names:?}");
    assert!(names.contains(&"level.wall-r3-c5-2") && names.contains(&"level.wall-r3-c5-8"), "{names:?}");
    Ok(())
}

#[test]
fn a_look_changes_walls_and_floors_and_a_torch_hangs_only_in_rooms() -> Result<()> {
    // The torch is beside a door, in the end of a wall between two rooms.
    let mut plan = plan("dungeon/set", "#######\n#..#..#\n#..#..#\n###T+##\n#.....#\n#######");
    plan.look = Some(Look { tint: Color::rgb(1., 0.6, 0.4), ..Look::default() });
    let mut play = built(plan)?;
    play.check()?;
    let world = &play.game().world;
    let named = |part: &str| -> Vec<Entity> {
        world.all::<Transform>().map(|(it, _)| it).filter(|it| world.label(*it).starts_with(part)).collect()
    };
    let torches = named("level.torch").into_iter().filter(|it| !world.label(*it)[6..].contains('.')).count();
    assert_eq!(torches, 1);
    let have_look = |part: &str| {
        let all = named(part);
        assert!(!all.is_empty(), "there is no {part}");
        all.into_iter().all(|it| world.has::<Look>(it))
    };
    assert!(have_look("level.wall-r1-c1") && have_look("level.floor-r"));
    let shared = |it: Entity| world.get::<Look>(it).is_some_and(|look| look.shared);
    assert!(named("level.floor-r").into_iter().all(shared), "each part takes the colors that it has");
    assert!(world.has::<Look>(world.find("level.door").unwrap()));
    assert!(!have_look("level.torch"));
    Ok(())
}

#[test]
fn a_storey_above_has_a_hole_for_the_stairs_and_rails_around_it() -> Result<()> {
    let mut above = plan("dungeon/set", "########\n#@.>>..#\n#......#\n########");
    above.ceiling = true;
    above.upper = vec!["########\n#      #\n#----.X#\n########".into()];
    let wrong = built(above.clone())?;
    let told = wrong.log().join("\n");
    assert!(told.contains("the stairs end at no floor") && told.contains("row 2, column 6 of storey 2"), "{told}");

    above.upper = vec!["########\n#--  ..#\n#----.X#\n########".into()];
    let mut play = built(above)?;
    play.check()?;
    let names: Vec<String> =
        play.game().world.all::<Mesh>().filter_map(|(it, _)| play.game().world.name(it)).map(Into::into).collect();
    let has = |name: &str| names.iter().any(|known| known == name);
    // A rail beside the open part, and none where the stairs arrive.
    assert!(has("level.up1-rail-r3-c6-4") && !has("level.up1-rail-r2-c6-4"), "{names:?}");
    // No ceiling below what is open, and one above it.
    assert!(!has("level.roof-r3-c2") && has("level.up1-roof-r3-c2") && has("level.roof-r3-c6"), "{names:?}");
    // Also not over the wall beside it, where it would be a ledge, but over the wall of the covered part.
    assert!(!has("level.roof-r3-c1") && has("level.up1-roof-r3-c1") && has("level.roof-r4-c7"), "{names:?}");
    // The hero walks up.
    assert_eq!(plan::find(&play.game().world, 'X')[0].at, Vec3::new(19.5, 3., -4.5));
    play.until(900, |game| game.crossed == 1)?;
    Ok(())
}

#[test]
fn a_large_level_has_few_colliders() -> Result<()> {
    let (edge, row) = ("#".repeat(42), format!("#{}#", ".".repeat(40)));
    let rows = std::iter::once(edge.as_str()).chain([row.as_str(); 40]).chain([edge.as_str()]).collect::<Vec<_>>();
    let play = built(plan("dungeon/set", &rows.join("\n")))?;
    let parts = |name: &str| -> usize {
        let shape = play.value(&format!("world/level.{name}/collider/shape/compound/parts")).unwrap();
        shape.as_array().unwrap().len()
    };
    // 1,764 cells of floor and 164 of wall.
    assert!(parts("solid-floor-1-stone") <= 36 && parts("solid-walls-1-stone") <= 24);
    Ok(())
}

#[test]
fn mistakes_name_the_row_and_the_column() -> Result<()> {
    let told = |rows: &str| -> Result<String> { Ok(built(plan("dungeon/set", rows))?.log().join("\n")) };
    for (rows, cause, fix) in [
        ("####\n#.Q#\n####", "nobody knows the letter `Q` in row 2, column 3", "legend = { \"Q\" = \"prefab\" }"),
        (
            "####\n#.+#\n#..#\n####",
            "a door or a window has to stand in a straight wall: the one in row 2, column 3",
            "to its left and right",
        ),
        ("####\n#.+#\n####", "a wall is behind the door in row 2, column 3", "a floor on both sides"),
        (
            "#####\n#.>.#\n#####",
            "the stairs have 1 cells and need 2 in a row in row 2, column 3",
            "draw the arrow 2 times",
        ),
        ("T##\n#.#\n###", "no room sees what hangs on the wall in row 1, column 1", "a floor beside it"),
        ("...\n.B.\n...", "there is no wall for what stands in row 2, column 2", "draw it beside a `#`"),
    ] {
        let told = told(rows)?;
        assert!(told.contains(cause) && told.contains(fix), "{rows}: {told}");
    }
    let nothing = built(Plan { rows: "...".into(), ..Plan::default() })?.log().join("\n");
    assert!(nothing.contains("the plan has no `set`"), "{nothing}");
    Ok(())
}

/// Every cell can be reached from the start.
#[test]
fn a_map_by_chance_is_connected_and_has_all_that_was_asked_for() {
    let mut maps = std::collections::BTreeSet::new();
    for seed in 0..400 {
        let walls = [("T".to_owned(), 6)].into();
        let things = [("b".to_owned(), 15)].into();
        let size = [16 + seed as u32 % 25, 12 + seed as u32 % 17];
        let dig = Dig { seed, size, rooms: 4 + seed as u32 % 7, walls, things, ..Dig::default() };
        let map = dig.draw();
        assert_eq!(map, dig.draw());
        let rows: Vec<Vec<char>> = map.lines().map(|row| row.chars().collect()).collect();
        assert_eq!([rows[0].len(), rows.len()], size.map(|n| n as usize));
        let is_open = |[x, y]: [usize; 2]| !matches!(rows[y][x], '#' | 'T');
        let all = || (0..rows.len()).flat_map(|y| (0..rows[0].len()).map(move |x| [x, y]));
        let start = all().find(|[x, y]| rows[*y][*x] == '@').expect("a start");
        let (mut seen, mut next) = (std::collections::BTreeSet::from([start]), vec![start]);
        while let Some([x, y]) = next.pop() {
            for cell in [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]] {
                if is_open(cell) && seen.insert(cell) {
                    next.push(cell);
                }
            }
        }
        assert_eq!(seen.len(), all().filter(|cell| is_open(*cell)).count(), "seed {seed}:\n{map}");
        let count = |letter: char| map.chars().filter(|known| *known == letter).count();
        assert_eq!((count('@'), count('X')), (1, 1), "seed {seed}:\n{map}");
        assert!((3..=5).contains(&count('!')), "seed {seed}:\n{map}");
        assert!(count('?') > 0, "seed {seed}:\n{map}");
        // A door has a wall on two sides and a way through.
        for [x, y] in all().filter(|[x, y]| rows[*y][*x] == '+') {
            let open = [[x + 1, y], [x, y - 1], [x - 1, y], [x, y + 1]].map(is_open);
            assert!(open[0] == open[2] && open[1] == open[3] && open[0] != open[1], "seed {seed}:\n{map}");
        }
        maps.insert(map);
    }
    assert!(maps.len() > 390);
}

/// Two storeys of a map by chance, or more: the stairs begin and end on a floor, and nothing is cut off by them.
#[test]
fn storeys_by_chance_are_joined_by_stairs() {
    let mut full = 0;
    for seed in 0..300 {
        let size = [14 + seed as u32 % 20, 12 + seed as u32 % 11];
        let things = [("b".to_owned(), 5), ("%".to_owned(), 9)].into();
        let dig = Dig { seed, size, storeys: 3, rooms: 5, things, ..Dig::default() };
        let maps = dig.storeys(2);
        assert_eq!(maps, dig.storeys(2));
        full += usize::from(maps.len() == 3);
        let sheets: Vec<Vec<Vec<char>>> =
            maps.iter().map(|map| map.lines().map(|row| row.chars().collect()).collect()).collect();
        let told = || format!("seed {seed}:\n{}", maps.join("\n\n"));
        let find = |sheet: &[Vec<char>], letters: &str| -> Vec<[usize; 2]> {
            let all = (0..sheet.len()).flat_map(|y| (0..sheet[0].len()).map(move |x| [x, y]));
            all.filter(|[x, y]| letters.contains(sheet[*y][*x])).collect()
        };
        // Where somebody comes in: at the start, and later at the end of the stairs.
        let mut comes = find(&sheets[0], "@")[0];
        for (storey, sheet) in sheets.iter().enumerate() {
            // Also not by the things that stand in the rooms.
            let is_open = |[x, y]: &[usize; 2]| !matches!(sheet[*y][*x], '#' | ' ' | '>' | '<' | '^' | 'v' | 'b' | '%');
            let (mut seen, mut next) = (std::collections::BTreeSet::from([comes]), vec![comes]);
            while let Some([x, y]) = next.pop() {
                for cell in [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]] {
                    if is_open(&cell) && seen.insert(cell) {
                        next.push(cell);
                    }
                }
            }
            let all = (0..sheet.len()).flat_map(|y| (0..sheet[0].len()).map(move |x| [x, y]));
            assert_eq!(seen.len(), all.filter(is_open).count(), "storey {storey}, {}", told());
            let stairs = find(sheet, "><^v");
            assert_eq!(find(sheet, "X").len(), usize::from(storey + 1 == sheets.len()), "{}", told());
            assert_eq!(find(sheet, "@").len(), usize::from(storey == 0), "{}", told());
            if storey + 1 == sheets.len() {
                assert!(stairs.is_empty(), "{}", told());
                continue;
            }
            let [[x, y], [far_x, far_y]] = stairs[..] else { panic!("{}", told()) };
            let (foot, landing) = match sheet[y][x] {
                '>' => ([x - 1, y], [far_x + 1, y]),
                '<' => ([far_x + 1, y], [x - 1, y]),
                'v' => ([x, y - 1], [x, far_y + 1]),
                _ => ([x, far_y + 1], [x, y - 1]),
            };
            let above = &sheets[storey + 1];
            assert!(sheet[foot[1]][foot[0]] == '.' && above[landing[1]][landing[0]] == '.', "{}", told());
            assert_eq!(find(above, " "), stairs, "{}", told());
            comes = landing;
        }
    }
    assert!(full > 280, "{full}");
}

/// Up the stairs to the end, through a level of two storeys.
#[test]
fn somebody_walks_through_two_storeys() -> Result<()> {
    for seed in [3, 4] {
        let random = Some(Dig { seed, storeys: 2, size: [18, 13], rooms: 4, foes: 0, ..Dig::default() });
        let mut play = built(Plan { set: "dungeon/set".into(), random, seed, ..Plan::default() })?;
        assert_eq!(plan::find(&play.game().world, 'X')[0].at.y, 3.);
        play.until(4000, |game| game.crossed == 1)?;
        play.check()?;
    }
    Ok(())
}

/// For a camera from above each storey over the lowest is one entity that fades, and nobody notices otherwise.
#[test]
fn a_storey_above_opens_as_a_whole() -> Result<()> {
    let random = Some(Dig { seed: 3, storeys: 2, size: [18, 13], rooms: 4, foes: 2, ..Dig::default() });
    let mut play = built(Plan { set: "dungeon/set".into(), random, seed: 3, opens: true, ..Plan::default() })?;
    let world = &play.game().world;
    let whole = world.find("level.up1").expect("the storey");
    assert!(world.get::<Fades>(whole).is_some_and(|own| own.above && own.to == 0.));
    let (mut below, mut above) = (0, 0);
    for (one, _) in world.all::<Mesh>() {
        let name = world.name(one).unwrap_or_default();
        let is_in = name.starts_with("level.up1.");
        let is_high = world.global(one).origin.y > 2.9;
        // What stands in the rooms keeps its name wherever it is.
        if name.contains("wall-r") || name.contains("floor-r") {
            assert_eq!(is_in, is_high, "{name}");
        }
        (below, above) = (below + u32::from(!is_in), above + u32::from(is_in));
    }
    assert!(below > 100 && above > 100, "{below} {above}");
    play.until(4000, |game| game.crossed == 1)?;
    play.check()
}

#[test]
fn maps_that_all_begin_with_an_empty_line_lie_over_one_another() -> Result<()> {
    let maps = |lead: &str, above: &str| {
        let mut all = plan("dungeon/set", &format!("{lead}#####\n#...#\n#...#\n#####"));
        all.upper = vec![format!("{above}#####\n#--.#\n#--X#\n#####")];
        all
    };
    for (lead, above) in [("", ""), ("\n", "\n"), ("\n", ""), ("\r\n", "\r\n")] {
        let play = built(maps(lead, above))?;
        assert_eq!(plan::find(&play.game().world, 'X')[0].row, 2, "{lead:?} {above:?}");
        assert_eq!(play.log().len(), 0, "{:?}", play.log());
    }
    // An empty line that only the upper one has is a row, which is one too many here.
    let log = built(maps("", "\n"))?.log();
    assert!(log.iter().any(|line| line.contains("this storey has 5 rows and the lowest one 4")), "{log:?}");
    Ok(())
}

#[test]
fn rooms_can_be_two_storeys_high_and_a_shaft_has_no_rail() -> Result<()> {
    let mut hall = plan("dungeon/set", "#######\n#..;;.#\n#..--.#\n###+###\n  #.#  \n  ###  ");
    (hall.high, hall.ceiling) = (2, true);
    let mut play = built(hall)?;
    play.check()?;
    let world = &play.game().world;
    let has = |name: &str| world.find(&format!("level.{name}")).is_some();
    assert!(has("up1-wall-r1-c3") && has("up1-wall-r4-c4") && has("up1-roof-r2-c2") && !has("roof-r2-c2"));
    // To the east of a cell is 1 and to the west 4.
    assert!(has("rail-r3-c3-1") && has("rail-r3-c6-4") && !has("rail-r2-c3-1") && !has("rail-r2-c6-4"));
    Ok(())
}

/// In an open hall nobody stands on air beside the walls of the storey above.
#[test]
fn a_floor_above_ends_with_its_walls() -> Result<()> {
    let mut hall = plan("dungeon/set", "#######\n#.....#\n#.....#\n#.....#\n#.....#\n#######");
    hall.upper = vec!["#######\n#..#--#\n#..#--#\n#######\n#-----#\n#######".into()];
    let mut play = built(hall)?;
    play.check()?;
    let game = play.game();
    // Beside the wall between the room and the open part, and beside the one across.
    let level = game.world.global(game.world.find("level").unwrap()).origin;
    for [x, z] in [[11.4, -13.5], [13.5, -8.8], [9.5, -4.4]] {
        let from = level + Vec3::new(x, 4., z);
        let hit = game.physics.ray(from, Vec3::DOWN, 10., &Default::default()).expect("the lowest floor");
        assert!(hit.point.y < 0.2, "at {x}, {z} something is at {}", hit.point.y);
    }
    let on_floor = game.physics.ray(level + Vec3::new(4.5, 4., -13.5), Vec3::DOWN, 10., &Default::default()).unwrap();
    assert!((on_floor.point.y - 3.).abs() < 0.1, "{}", on_floor.point.y);
    Ok(())
}

/// Ways around walls and through doors that open for whoever comes.
#[test]
fn somebody_finds_the_way_through_three_levels() -> Result<()> {
    let mut play = Play::<Demo>::new(1)?;
    play.until(6000, |game| game.crossed == 3)?;
    play.check()
}
