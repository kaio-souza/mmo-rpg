//! A* over 8 directions. Every step takes the same time in game, but a
//! diagonal costs a bit more here so paths prefer straight lines. A diagonal
//! cannot cut a corner (both side tiles must be free).

use crate::TileMap;
use base::{Direction, TilePos};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Maps up to this many tiles search with flat arrays (12 bytes a tile per
/// thread, kept between searches); larger ones with a tree.
const FLAT_MAX_TILES: usize = 1 << 20;

/// The flat search's memory, one per thread. A tile's `g` and `prev` count
/// only when its `stamp` is this search's, so nothing is cleared between
/// searches.
#[derive(Default)]
struct Flat {
    stamp: Vec<u32>,
    g: Vec<u32>,
    /// Index of the tile it was reached from; `u32::MAX` for the start.
    prev: Vec<u32>,
    search: u32,
    open: BinaryHeap<Reverse<(u32, u32, u32, TilePos)>>,
}

thread_local! {
    static FLAT: RefCell<Flat> = RefCell::new(Flat::default());
}

const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 11;

fn heuristic(a: TilePos, b: TilePos) -> u32 {
    let dx = a.x.abs_diff(b.x);
    let dy = a.y.abs_diff(b.y);
    STRAIGHT * dx.max(dy) + (DIAGONAL - STRAIGHT) * dx.min(dy)
}

/// Steps from `from` to `to` (without `from`, with `to`). `None` when `to`
/// blocks or is not reached within `max_nodes` expanded nodes.
pub fn path(map: &TileMap, from: TilePos, to: TilePos, max_nodes: u32) -> Option<Vec<TilePos>> {
    path_avoiding(map, from, to, max_nodes, |_| false)
}

/// Like [`path`], but tiles for which `avoid` is true are also closed
/// (occupied tiles near the walker). Corners are judged by the
/// map only.
pub fn path_avoiding(
    map: &TileMap,
    from: TilePos,
    to: TilePos,
    max_nodes: u32,
    avoid: impl Fn(TilePos) -> bool,
) -> Option<Vec<TilePos>> {
    if from == to {
        return Some(Vec::new());
    }
    if map.blocks_movement(to) || avoid(to) {
        return None;
    }
    if map.len() <= FLAT_MAX_TILES
        && let Some(start) = map.index(from)
    {
        return FLAT.with(|f| match f.try_borrow_mut() {
            Ok(mut f) => flat(&mut f, map, from, start, to, max_nodes, &avoid),
            // Only if `avoid` itself searched a path on this thread.
            Err(_) => tree(map, from, to, max_nodes, &avoid),
        });
    }
    tree(map, from, to, max_nodes, &avoid)
}

/// The search with flat arrays: the same nodes in the same order as
/// [`tree`], so the same path.
fn flat(
    f: &mut Flat,
    map: &TileMap,
    from: TilePos,
    start: usize,
    to: TilePos,
    max_nodes: u32,
    avoid: &impl Fn(TilePos) -> bool,
) -> Option<Vec<TilePos>> {
    let n = map.len();
    if f.stamp.len() < n {
        f.stamp.resize(n, 0);
        f.g.resize(n, 0);
        f.prev.resize(n, 0);
    }
    f.search = f.search.wrapping_add(1);
    if f.search == 0 {
        f.stamp.iter_mut().for_each(|s| *s = 0);
        f.search = 1;
    }
    let search = f.search;
    f.open.clear();
    let set = |f: &mut Flat, i: usize, g: u32, prev: u32| {
        if let (Some(s), Some(gs), Some(p)) = (f.stamp.get_mut(i), f.g.get_mut(i), f.prev.get_mut(i)) {
            *s = search;
            *gs = g;
            *p = prev;
        }
    };
    let g_of = |f: &Flat, i: usize| -> Option<u32> {
        (f.stamp.get(i) == Some(&search)).then(|| f.g.get(i).copied().unwrap_or(0))
    };
    set(f, start, 0, u32::MAX);
    let mut seq = 0u32;
    f.open
        .push(Reverse((heuristic(from, to), heuristic(from, to), seq, from)));
    let mut expanded = 0u32;
    while let Some(Reverse((_, _, _, cur))) = f.open.pop() {
        let Some(ci) = map.index(cur) else { continue };
        if cur == to {
            let mut steps = vec![cur];
            let mut at = ci;
            while let Some(&prev) = f.prev.get(at) {
                if prev == u32::MAX || prev as usize == start {
                    break;
                }
                steps.push(map.pos_of(prev as usize));
                at = prev as usize;
            }
            steps.reverse();
            return Some(steps);
        }
        expanded += 1;
        if expanded > max_nodes {
            return None;
        }
        let g = g_of(f, ci).unwrap_or(0);
        for dir in Direction::ALL {
            let next = cur.step(dir);
            if next == cur || map.blocks_movement(next) || avoid(next) {
                continue;
            }
            let cost = if dir.is_diagonal() {
                let (dx, dy) = dir.delta();
                let side_a = TilePos::new(cur.x.saturating_add(dx), cur.y);
                let side_b = TilePos::new(cur.x, cur.y.saturating_add(dy));
                if map.blocks_movement(side_a) || map.blocks_movement(side_b) {
                    continue;
                }
                DIAGONAL
            } else {
                STRAIGHT
            };
            let Some(ni) = map.index(next) else { continue };
            let ng = g + cost;
            if g_of(f, ni).is_some_and(|old| old <= ng) {
                continue;
            }
            set(f, ni, ng, ci as u32);
            seq += 1;
            let h = heuristic(next, to);
            f.open.push(Reverse((ng + h, h, seq, next)));
        }
    }
    None
}

/// The search with a tree of reached tiles, for maps too large for
/// [`flat`] and starts off the map (a neighbour's tile at the seam).
fn tree(
    map: &TileMap,
    from: TilePos,
    to: TilePos,
    max_nodes: u32,
    avoid: &impl Fn(TilePos) -> bool,
) -> Option<Vec<TilePos>> {
    // (f, h, insertion order) makes the choice between equal nodes fixed.
    let mut open: BinaryHeap<Reverse<(u32, u32, u32, TilePos)>> = BinaryHeap::new();
    let mut came: BTreeMap<TilePos, (u32, Option<TilePos>)> = BTreeMap::new();
    let mut seq = 0u32;
    came.insert(from, (0, None));
    open.push(Reverse((heuristic(from, to), heuristic(from, to), seq, from)));
    let mut expanded = 0u32;
    while let Some(Reverse((_, _, _, cur))) = open.pop() {
        if cur == to {
            let mut steps = vec![cur];
            let mut at = cur;
            while let Some((_, Some(prev))) = came.get(&at) {
                if *prev == from {
                    break;
                }
                steps.push(*prev);
                at = *prev;
            }
            steps.reverse();
            return Some(steps);
        }
        expanded += 1;
        if expanded > max_nodes {
            return None;
        }
        let g = came.get(&cur).map_or(0, |c| c.0);
        for dir in Direction::ALL {
            let next = cur.step(dir);
            if next == cur || map.blocks_movement(next) || avoid(next) {
                continue;
            }
            let cost = if dir.is_diagonal() {
                let (dx, dy) = dir.delta();
                let side_a = TilePos::new(cur.x.saturating_add(dx), cur.y);
                let side_b = TilePos::new(cur.x, cur.y.saturating_add(dy));
                if map.blocks_movement(side_a) || map.blocks_movement(side_b) {
                    continue;
                }
                DIAGONAL
            } else {
                STRAIGHT
            };
            let ng = g + cost;
            if came.get(&next).is_some_and(|(old, _)| *old <= ng) {
                continue;
            }
            came.insert(next, (ng, Some(cur)));
            seq += 1;
            let h = heuristic(next, to);
            open.push(Reverse((ng + h, h, seq, next)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> TilePos {
        TilePos::new(x, y)
    }

    fn valid(map: &TileMap, from: TilePos, steps: &[TilePos]) {
        let mut at = from;
        for s in steps {
            assert_eq!(at.distance(*s), 1, "{at:?} -> {s:?}");
            assert!(!map.blocks_movement(*s));
            at = *s;
        }
    }

    #[test]
    fn around_a_wall() {
        let m = TileMap::from_rows(
            p(0, 0),
            &[
                ".....", //
                ".###.", ".....",
            ],
        )
        .unwrap();
        let steps = path(&m, p(2, 0), p(2, 2), 100).unwrap();
        valid(&m, p(2, 0), &steps);
        assert_eq!(steps.last(), Some(&p(2, 2)));
        // No corner cutting: down the left side, then along the bottom.
        assert_eq!(steps.len(), 6);
    }

    #[test]
    fn straight_and_diagonal() {
        let m = TileMap::from_rows(p(0, 0), &["....", "....", "...."]).unwrap();
        assert_eq!(
            path(&m, p(0, 0), p(3, 0), 100).unwrap(),
            [p(1, 0), p(2, 0), p(3, 0)]
        );
        assert_eq!(path(&m, p(0, 0), p(2, 2), 100).unwrap(), [p(1, 1), p(2, 2)]);
        assert_eq!(path(&m, p(1, 1), p(1, 1), 100).unwrap(), []);
    }

    #[test]
    fn no_corner_cutting() {
        let m = TileMap::from_rows(p(0, 0), &[".#", ".."]).unwrap();
        let steps = path(&m, p(0, 0), p(1, 1), 100).unwrap();
        assert_eq!(steps, [p(0, 1), p(1, 1)]);
    }

    #[test]
    fn blocked_unreachable_and_limit() {
        let m = TileMap::from_rows(p(0, 0), &["..#..", "..#..", "..#.."]).unwrap();
        assert_eq!(path(&m, p(0, 0), p(2, 0), 100), None);
        assert_eq!(path(&m, p(0, 0), p(4, 0), 1000), None);
        let open = TileMap::from_rows(p(0, 0), &["..........", ".........."]).unwrap();
        assert_eq!(path(&open, p(0, 0), p(9, 1), 3), None);
    }

    #[test]
    fn avoiding_goes_around_an_occupied_tile() {
        let map =
            TileMap::from_rows(TilePos::new(0, 0), &["#####", "#...#", "#...#", "#...#", "#####"]).unwrap();
        let busy = p(2, 2);
        let steps = path_avoiding(&map, p(1, 2), p(3, 2), 100, |t| t == busy).unwrap();
        assert!(!steps.contains(&busy));
        valid(&map, p(1, 2), &steps);
        assert_eq!(path_avoiding(&map, p(1, 2), busy, 100, |t| t == busy), None);
    }

    /// The flat search and the tree give the same path on random maps,
    /// with and without tiles to avoid, and with a node limit.
    #[test]
    fn flat_and_tree_agree() {
        let mut seed = 0x1234_5678_9abc_def1u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for permille in [0, 150, 300] {
            let rows: Vec<String> = (0..20)
                .map(|_| {
                    (0..24)
                        .map(|_| if next() % 1000 < permille { '#' } else { '.' })
                        .collect()
                })
                .collect();
            let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
            let m = TileMap::from_rows(p(-5, 3), &refs).unwrap();
            for _ in 0..400 {
                let a = p(-5 + (next() % 24) as i32, 3 + (next() % 20) as i32);
                let b = p(-5 + (next() % 24) as i32, 3 + (next() % 20) as i32);
                let busy = p(-5 + (next() % 24) as i32, 3 + (next() % 20) as i32);
                let limit = [8, 60, 4096][(next() % 3) as usize];
                let avoid = |t: TilePos| t == busy;
                assert_eq!(
                    path_avoiding(&m, a, b, limit, avoid),
                    if a == b || m.blocks_movement(b) || avoid(b) {
                        if a == b { Some(Vec::new()) } else { None }
                    } else {
                        tree(&m, a, b, limit, &avoid)
                    },
                    "{a:?} -> {b:?} avoiding {busy:?}, limit {limit}"
                );
            }
        }
    }

    #[test]
    fn deterministic() {
        let m = TileMap::from_rows(p(0, 0), &["......", "......", "......", "......"]).unwrap();
        let a = path(&m, p(0, 3), p(5, 0), 100);
        for _ in 0..10 {
            assert_eq!(path(&m, p(0, 3), p(5, 0), 100), a);
        }
    }
}
