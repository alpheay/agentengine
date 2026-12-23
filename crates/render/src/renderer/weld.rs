//! Makes meshes cheap to draw without changing a triangle: equal vertices are
//! stored once, and triangles that share vertices follow each other so that
//! the graphics card can reuse its results.
use std::{collections::HashMap, hash::Hash};

/// The number of the first equal vertex, for every vertex.
pub fn same<K: Eq + Hash>(count: usize, key: impl Fn(usize) -> K) -> Vec<u32> {
    let mut known = HashMap::with_capacity(count);
    (0..count).map(|i| *known.entry(key(i)).or_insert(i as u32)).collect()
}

/// How many recent vertices the order counts on.
const RECENT: usize = 24;

/// The triangles in an order that reuses recent vertices. This is the "tipsy"
/// method of Sander, Nehab and Barczak: walk from vertex to vertex and draw all
/// that is left around each.
pub fn order(indices: &[u32], vertices: usize) -> Vec<u32> {
    let triangles = indices.as_chunks::<3>().0;
    let mut left = vec![0_u32; vertices];
    for i in indices {
        left[*i as usize] += 1;
    }
    // The triangles around each vertex, one vertex after the other.
    let mut first = Vec::with_capacity(vertices + 1);
    let mut total = 0;
    for n in &left {
        first.push(total);
        total += *n as usize;
    }
    first.push(total);
    let mut next = first.clone();
    let mut around = vec![0_u32; total];
    for (t, triangle) in triangles.iter().enumerate() {
        for v in triangle {
            around[next[*v as usize]] = t as u32;
            next[*v as usize] += 1;
        }
    }
    let mut result = Vec::with_capacity(indices.len());
    let mut done = vec![false; triangles.len()];
    let mut seen = vec![0_usize; vertices];
    let mut now = RECENT + 1;
    let mut trail = Vec::new();
    let mut start = 0;
    let mut center = indices.first().map(|i| *i as usize);
    while let Some(c) = center {
        let mut near = Vec::new();
        for t in &around[first[c]..first[c + 1]] {
            if std::mem::replace(&mut done[*t as usize], true) {
                continue;
            }
            for v in triangles[*t as usize] {
                let v = v as usize;
                result.push(v as u32);
                near.push(v);
                trail.push(v);
                left[v] -= 1;
                if now - seen[v] > RECENT {
                    seen[v] = now;
                    now += 1;
                }
            }
        }
        // Go on with the oldest neighbor whose triangles still find it in the cache.
        let fits = |v: usize| {
            let age = now - seen[v];
            if age + 2 * left[v] as usize <= RECENT { age } else { 0 }
        };
        center = near.into_iter().filter(|v| left[*v] > 0).max_by_key(|v| fits(*v));
        while center.is_none()
            && let Some(v) = trail.pop()
        {
            center = (left[v] > 0).then_some(v);
        }
        while center.is_none() && start < vertices {
            center = (left[start] > 0).then_some(start);
            start += 1;
        }
    }
    result
}

/// New numbers for the vertices in the order of their first use, and the old
/// vertices in that order. Unused ones are gone.
pub fn renumber<'a>(vertices: usize, lists: impl IntoIterator<Item = &'a mut Vec<u32>>) -> Vec<u32> {
    let mut number = vec![u32::MAX; vertices];
    let mut old = Vec::new();
    for i in lists.into_iter().flatten() {
        let n = &mut number[*i as usize];
        if *n == u32::MAX {
            *n = old.len() as u32;
            old.push(*i);
        }
        *i = *n;
    }
    old
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vertices computed per triangle with a simple cache.
    fn misses(indices: &[u32]) -> f64 {
        let mut cache = std::collections::VecDeque::new();
        let mut misses = 0;
        for i in indices {
            if !cache.contains(i) {
                misses += 1;
                cache.push_back(*i);
                if cache.len() > RECENT {
                    cache.pop_front();
                }
            }
        }
        f64::from(misses) / (indices.len() / 3) as f64
    }

    #[test]
    fn order_keeps_triangles_and_reuses_vertices() {
        let n = 40;
        let mut grid = Vec::new();
        for i in 0..n * n {
            // Hop around the grid so that neighbors are far apart.
            let i = i * 607 % (n * n);
            let v = i / n * (n + 1) + i % n;
            grid.extend([v, v + 1, v + n + 1, v + 1, v + n + 2, v + n + 1]);
        }
        let sorted = |list: &[u32]| {
            let mut t = list.as_chunks::<3>().0.to_vec();
            t.sort_unstable();
            t
        };
        let better = order(&grid, (n as usize + 1).pow(2));
        assert_eq!(sorted(&grid), sorted(&better));
        assert!(misses(&grid) > 1.9);
        assert!(misses(&better) < 0.8, "{}", misses(&better));
    }

    #[test]
    fn equal_vertices_become_one() {
        let points = [7, 8, 7, 9, 8];
        let same = same(points.len(), |i| points[i]);
        assert_eq!(same, [0, 1, 0, 3, 1]);
        let mut list = vec![3, 1, 0];
        assert_eq!(renumber(5, [&mut list]), [3, 1, 0]);
        assert_eq!(list, [0, 1, 2]);
    }
}
