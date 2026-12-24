//! Places that belong together and cover each column only once, so that they can be drawn flat.
use super::voxels::{NONE, Places, SIDES};
use std::collections::VecDeque;

/// The region of a place that has none.
pub(crate) const NOWHERE: u16 = 0;

pub(crate) struct Regions {
    /// For each place. The first region is 1.
    pub of: Vec<u16>,
    /// Like `of`, and also for places just outside of a region. Only for looking up heights.
    pub near: Vec<u16>,
    /// The area of each region, from 1.
    pub areas: Vec<u8>,
    /// For each place inside of the tile, a number for all that are connected when nobody has a width.
    pub thin: Vec<u16>,
}

/// The inner square of a field, without its border.
#[derive(Clone, Copy)]
pub(crate) struct Inside {
    pub border: i32,
    pub size: i32,
}

impl Inside {
    pub fn has(&self, (x, z): (i32, i32)) -> bool {
        let range = self.border..self.border + self.size;
        range.contains(&x) && range.contains(&z)
    }
}

/// Number what is connected inside of the tile. Called before the places are narrowed down.
pub(crate) fn thin(places: &Places, inside: Inside) -> Vec<u16> {
    let mut thin = vec![NOWHERE; places.count()];
    let mut count = NOWHERE;
    let mut open = Vec::new();
    for start in 0..places.count() {
        if places.area[start] == 0 || thin[start] != NOWHERE || !inside.has(places.cell(start)) || count == u16::MAX {
            continue;
        }
        count += 1;
        thin[start] = count;
        open.push(start);
        while let Some(place) = open.pop() {
            for next in places.beside[place].into_iter().filter(|next| *next != NONE).map(|next| next as usize) {
                if thin[next] == NOWHERE && inside.has(places.cell(next)) {
                    thin[next] = count;
                    open.push(next);
                }
            }
        }
    }
    thin
}

impl Regions {
    pub fn new(places: &Places, inside: Inside, thin: Vec<u16>) -> Self {
        let mut regions = Self { of: vec![NOWHERE; places.count()], near: Vec::new(), areas: vec![0], thin };
        for start in 0..places.count() {
            let free = places.area[start] != 0 && regions.of[start] == NOWHERE && inside.has(places.cell(start));
            // More regions than numbers cannot happen with a sensible size of a tile.
            if free && regions.areas.len() < usize::from(u16::MAX) - 8 {
                regions.fill(places, inside, start);
            }
        }
        regions.near = regions.of.clone();
        // The outline of a region is simplified and can leave it by a cell or two.
        for _ in 0..2 {
            let before = regions.near.clone();
            for place in 0..places.count() {
                if before[place] != NOWHERE {
                    continue;
                }
                let (x, z) = places.cell(place);
                let beside = SIDES.iter().flat_map(|(dx, dz)| places.at(x + dx, z + dz));
                // Not `beside` of the places, which is cut where nobody can be.
                let near = beside.filter(|other| {
                    before[*other] != NOWHERE && (places.floor[*other] - places.floor[place]).abs() < STEP_NEAR
                });
                let near = near
                    .map(|other| before[other])
                    .find(|region| places.at(x, z).all(|other| regions.near[other] != *region))
                    .filter(|region| !is_ledge(places, &regions.near, place, *region));
                regions.near[place] = near.unwrap_or(NOWHERE);
            }
        }
        regions
    }

    /// Spread from a place over everything of the same area, once in each column. Ground that is beside it at another
    /// height, such as the side of a ramp, gets a region of its own. So a region has one height at each point.
    fn fill(&mut self, places: &Places, inside: Inside, start: usize) {
        let region = self.areas.len() as u16;
        let area = places.area[start];
        self.areas.push(area);
        self.of[start] = region;
        let mut open = VecDeque::from([start]);
        while let Some(place) = open.pop_front() {
            for next in places.beside[place].into_iter().filter(|next| *next != NONE).map(|next| next as usize) {
                let (x, z) = places.cell(next);
                if self.of[next] == NOWHERE
                    && places.area[next] == area
                    && inside.has((x, z))
                    && places.at(x, z).all(|other| self.of[other] != region)
                    && !is_ledge(places, &self.of, next, region)
                {
                    self.of[next] = region;
                    open.push_back(next);
                }
            }
        }
    }
}

/// Whether a place is beside a much higher or lower one of a region.
fn is_ledge(places: &Places, regions: &[u16], place: usize, region: u16) -> bool {
    let (x, z) = places.cell(place);
    let around = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (x + dx, z + dz)));
    around
        .flat_map(|(x, z)| places.at(x, z))
        .any(|other| regions[other] == region && (places.floor[other] - places.floor[place]).abs() >= STEP_NEAR)
}

/// How much two places beside each other may differ in height to be used for the same slope.
const STEP_NEAR: f32 = 1.;
