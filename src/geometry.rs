#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);

pub const MAX_DISTANCE: u32 = 100;

// All coordinates are physical screen pixels. Opposite edges may meet when
// the perpendicular spans overlap or their endpoints are within reach.
pub fn snap(moving: Rect, work: Rect, peers: &[Rect], distance: u32) -> (i32, i32) {
    if distance == 0 {
        return (0, 0);
    }
    let Rect(l, t, r, b) = moving;
    let Rect(wl, wt, wr, wb) = work;
    let mut x = None;
    let mut y = None;
    let consider = |best: &mut Option<i32>, from: i32, to: i32| {
        let gap = to.abs_diff(from);
        if gap <= distance && best.is_none_or(|d| gap < d.unsigned_abs()) {
            *best = Some(to.saturating_sub(from));
        }
    };
    consider(&mut x, l, wl);
    consider(&mut x, r, wr);
    consider(&mut y, t, wt);
    consider(&mut y, b, wb);
    for &Rect(pl, pt, pr, pb) in peers {
        let near_x = l.abs_diff(pr) <= distance || r.abs_diff(pl) <= distance;
        let near_y = t.abs_diff(pb) <= distance || b.abs_diff(pt) <= distance;
        if near_x && (near_y || t < pb && b > pt) {
            consider(&mut x, l, pr);
            consider(&mut x, r, pl);
            consider(&mut y, t, pt);
            consider(&mut y, b, pb);
        }
        if near_y && (near_x || l < pr && r > pl) {
            consider(&mut y, t, pb);
            consider(&mut y, b, pt);
            consider(&mut x, l, pl);
            consider(&mut x, r, pr);
        }
    }
    (x.unwrap_or(0), y.unwrap_or(0))
}

pub fn center(raw: Rect, visible: Rect, monitor: Rect) -> (i32, i32) {
    // Windows positions the raw rectangle, including the invisible resize border.
    let axis = |origin: i32, lo: i32, hi: i32, a: i32, b: i32| {
        let delta = (a as i64 + b as i64 - lo as i64 - hi as i64).div_euclid(2);
        (origin as i64 + delta).clamp(i32::MIN as i64, i32::MAX as i64) as i32
    };
    (
        axis(raw.0, visible.0, visible.2, monitor.0, monitor.2),
        axis(raw.1, visible.1, visible.3, monitor.1, monitor.3),
    )
}

pub fn parse_distance(s: &str) -> Option<u32> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|&px| px <= MAX_DISTANCE)
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORK: Rect = Rect(0, 0, 1920, 1040);
    const PEER: Rect = Rect(400, 300, 800, 700);

    #[test]
    fn threshold_is_inclusive_and_does_not_pull_the_other_axis() {
        let r = Rect(12, 13, 512, 313);
        assert_eq!(snap(r, WORK, &[], 12), (-12, 0));
        assert_eq!(snap(r, WORK, &[], 11), (0, 0));
    }

    #[test]
    fn zero_disables_and_corners_snap_from_either_side() {
        let r = Rect(1423, 735, 1923, 1035);
        assert_eq!(snap(r, WORK, &[], 0), (0, 0));
        assert_eq!(snap(r, WORK, &[], 5), (-3, 5));
        assert_eq!(snap(Rect(-2, 3, 200, 200), WORK, &[], 4), (2, -3));
    }

    #[test]
    fn adjacent_edges_and_matching_endpoints_align() {
        let cases = [
            (Rect(805, 304, 1205, 600), (-5, -4)),
            (Rect(120, 406, 404, 698), (-4, 2)),
            (Rect(398, 100, 610, 295), (2, 5)),
            (Rect(550, 697, 804, 910), (-4, 3)),
            (Rect(808, 708, 1010, 910), (-8, -8)),
        ];
        for (r, want) in cases {
            assert_eq!(snap(r, WORK, &[PEER], 8), want, "{r:?}");
        }
    }

    #[test]
    fn distant_edges_and_overlaid_windows_do_not_attract() {
        for r in [Rect(803, 820, 950, 970), Rect(402, 303, 730, 640)] {
            assert_eq!(snap(r, WORK, &[PEER], 10), (0, 0));
        }
    }

    #[test]
    fn nearest_edge_wins_and_exact_contact_is_stable() {
        let second = Rect(1108, 430, 1500, 750);
        assert_eq!(
            snap(Rect(809, 350, 1105, 600), WORK, &[PEER, second], 10),
            (3, 0)
        );
        assert_eq!(
            snap(Rect(800, 350, 1105, 600), WORK, &[second, PEER], 10),
            (0, 0)
        );
    }

    #[test]
    fn left_monitor_and_taskbar_offsets_use_screen_coordinates() {
        let work = Rect(-2560, -300, -40, 1140);
        assert_eq!(snap(Rect(-2556, -298, -1500, 150), work, &[], 6), (-4, -2));
        assert_eq!(snap(Rect(-400, 100, -33, 1134), work, &[], 7), (-7, 6));
    }

    #[test]
    fn center_aligns_visible_frame_on_full_monitor_including_taskbar() {
        let raw = Rect(92, 100, 908, 708);
        let visible = Rect(100, 100, 900, 700);
        assert_eq!(center(raw, visible, Rect(0, 0, 1920, 1080)), (552, 240));
        assert_eq!(center(raw, visible, Rect(-1920, -200, 0, 880)), (-1368, 40));
    }

    #[test]
    fn oversized_and_odd_windows_stay_centered_without_resizing() {
        let r = Rect(0, 0, 2001, 601);
        assert_eq!(center(r, r, Rect(0, 0, 1920, 1080)), (-41, 239));
    }

    #[test]
    fn only_bounded_decimal_pixels_are_valid() {
        for (s, n) in [("0", 0), ("1", 1), ("12", 12), ("100", 100)] {
            assert_eq!(parse_distance(s), Some(n));
        }
        for s in ["", "-1", "+1", "101", "99999999999", "1x", " 1"] {
            assert_eq!(parse_distance(s), None);
        }
    }
}
