//! How a body moves between a delve's walls (DG-11). Shared so the client's prediction
//! stops exactly where the server does.

/// Half the width of a hero, in tiles: how far its centre stays from a wall. Under half a
/// tile, so the middle of any floor cell is always somewhere a hero can stand.
pub const BODY_RADIUS: f64 = 0.4;

fn cell(v: f64) -> i64 {
    v.floor() as i64
}

/// Is every corner of a body at `p` over an open cell?
fn fits(p: (f64, f64), open: &impl Fn(i64, i64) -> bool) -> bool {
    [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .iter()
        .all(|(sx, sy)| open(cell(p.0 + sx * BODY_RADIUS), cell(p.1 + sy * BODY_RADIUS)))
}

/// Move from `from` by `delta`, sliding along walls and easing into a doorway that is only
/// clipped at its edge. `open_cell` says whether a cell can be stood in.
///
/// The cell the body stands in always counts as open, so a hero can walk off a mover
/// that shut under them.
pub fn slide(
    from: (f64, f64),
    delta: (f64, f64),
    open_cell: impl Fn(i64, i64) -> bool,
) -> (f64, f64) {
    let here = (cell(from.0), cell(from.1));
    let open = |x: i64, y: i64| (x, y) == here || open_cell(x, y);
    let full = (from.0 + delta.0, from.1 + delta.1);
    // Put somewhere a body does not fit: let it walk out by its centre alone.
    if !fits(from, &open) {
        return if open(cell(full.0), cell(full.1)) { full } else { from };
    }
    if fits(full, &open) {
        return full;
    }
    let (x, y) = ((full.0, from.1), (from.0, full.1));
    if delta.0 != 0.0 && fits(x, &open) {
        return x;
    }
    if delta.1 != 0.0 && fits(y, &open) {
        return y;
    }
    // Blocked head-on. If the cell straight ahead is open, step toward the middle of our
    // own row or column until the body clears the edge.
    let step = delta.0.hypot(delta.1);
    let (cx, cy) = (cell(from.0), cell(from.1));
    let toward = |v: f64, c: i64| (c as f64 + 0.5 - v).clamp(-step, step);
    if delta.0.abs() > delta.1.abs() && open(cx + delta.0.signum() as i64, cy) {
        return (from.0, from.1 + toward(from.1, cy));
    }
    if delta.1.abs() > delta.0.abs() && open(cx, cy + delta.1.signum() as i64) {
        return (from.0 + toward(from.0, cx), from.1);
    }
    from
}

/// The way somebody goes who means to go `want` through perfume, `toward` being the way to what
/// is on offer (DG-97). Standing still, nobody is moved.
pub fn turned(want: (f64, f64), toward: (f64, f64), pull: f64) -> (f64, f64) {
    let (much, far) = (want.0.hypot(want.1).min(1.0), toward.0.hypot(toward.1));
    if much < 1e-6 || far < 0.2 {
        return want;
    }
    let to = (want.0 + toward.0 / far * pull * much, want.1 + toward.1 / far * pull * much);
    let long = to.0.hypot(to.1).max(much);
    (to.0 / long * much, to.1 / long * much)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfume_turns_whoever_walks_and_slows_whoever_walks_against_it() {
        assert_eq!(turned((0.0, 0.0), (5.0, 0.0), 0.7), (0.0, 0.0));
        let across = turned((0.0, 1.0), (5.0, 0.0), 0.7);
        assert!(across.0 > 0.4 && across.1 > 0.4 && across.0.hypot(across.1) < 1.0 + 1e-9, "{across:?}");
        let against = turned((-1.0, 0.0), (5.0, 0.0), 0.7);
        assert!(against.0 < -0.2 && against.0 > -0.5, "{against:?}");
        assert_eq!(turned((1.0, 0.0), (5.0, 0.0), 0.7), (1.0, 0.0));
    }

    /// A wall along column 3, with a one-cell doorway in row 5.
    fn open(x: i64, y: i64) -> bool {
        x != 3 || y == 5
    }

    fn walk(mut p: (f64, f64), d: (f64, f64), n: usize) -> (f64, f64) {
        for _ in 0..n {
            p = slide(p, d, open);
        }
        p
    }

    #[test]
    fn a_body_stops_short_of_a_wall() {
        let p = walk((1.5, 1.5), (0.2, 0.0), 50);
        assert!(p.0 <= 3.0 - BODY_RADIUS && p.0 > 3.0 - BODY_RADIUS - 0.2, "{p:?}");
    }

    #[test]
    fn it_slides_along_a_wall() {
        let p = walk((2.5, 1.5), (0.14, 0.14), 20);
        assert!(p.0 <= 3.0 - BODY_RADIUS && p.1 > 3.5, "{p:?}");
    }

    #[test]
    fn a_doorway_met_off_centre_is_walked_through() {
        let p = walk((1.5, 5.9), (0.2, 0.0), 30);
        assert!(p.0 > 4.5, "{p:?}");
    }

    #[test]
    fn a_body_whose_own_cell_shut_under_it_walks_off() {
        let shut = |x: i64, y: i64| (x, y) != (3, 1) && x >= 0 && y >= 0;
        let mut p = (3.5, 1.5);
        for _ in 0..10 {
            p = slide(p, (0.0, 0.2), shut);
        }
        assert!(cell(p.1) >= 2, "{p:?}");
    }

    #[test]
    fn a_body_already_against_a_wall_can_leave() {
        let p = walk((2.9, 1.5), (-0.2, 0.0), 5);
        assert!(p.0 < 2.0, "{p:?}");
    }
}
