//! A place on screen that follows its target: a cell's move at once, a
//! longer one eased in over a few frames so the eye can follow it.

use std::time::{Duration, Instant};

/// Between steps of a glide.
pub const STEP: Duration = Duration::from_millis(8);

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Glide {
    at: Option<usize>,
    /// When the next step falls due; `None` once settled.
    due: Option<Instant>,
}

impl Glide {
    /// Where to draw `target` at `now`: each [`STEP`] closes a third of
    /// the way left, the first at once.
    pub fn follow(&mut self, target: usize, now: Instant) -> usize {
        let mut at = self.at.unwrap_or(target);
        if at.abs_diff(target) <= 1 {
            self.due = None;
            at = target;
        }
        let mut due = self.due.unwrap_or(now);
        while at != target && due <= now {
            let left = at.abs_diff(target).div_ceil(3);
            at = if at < target { at + left } else { at - left };
            due += STEP;
        }
        self.due = (at != target).then_some(due);
        self.at = Some(at);
        at
    }

    /// When the next step falls due, if a glide is under way.
    pub fn next(&self) -> Option<Instant> {
        self.due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_moves_at_once() {
        let (mut g, t0) = (Glide::default(), Instant::now());
        assert_eq!(g.follow(5, t0), 5, "starts where it is put");
        assert_eq!((g.follow(6, t0), g.follow(5, t0)), (6, 5));
        assert_eq!(g.next(), None);
    }

    #[test]
    fn a_jump_eases_in_a_step_at_a_time() {
        let (mut g, t0) = (Glide::default(), Instant::now());
        g.follow(0, t0);
        let at = |g: &mut Glide, steps| g.follow(12, t0 + STEP * steps);
        assert_eq!(at(&mut g, 0), 4, "the first at once");
        assert_eq!(g.next(), Some(t0 + STEP));
        assert_eq!(at(&mut g, 0), 4, "not yet due");
        assert_eq!([at(&mut g, 1), at(&mut g, 2), at(&mut g, 3)], [7, 9, 10]);
        assert_eq!(at(&mut g, 4), 11);
        assert_eq!(at(&mut g, 5), 12);
        assert_eq!(g.next(), None, "settled");
    }

    #[test]
    fn a_late_frame_catches_up_and_a_jump_goes_back_too() {
        let (mut g, t0) = (Glide::default(), Instant::now());
        g.follow(12, t0);
        g.follow(0, t0);
        assert_eq!(g.follow(0, t0 + STEP * 2), 3, "steps due at 0, 1, 2");
        assert_eq!(g.follow(0, t0 + STEP * 60), 0);
        g.follow(9, t0 + STEP * 70);
        let t = t0 + STEP * 70;
        assert_eq!(g.follow(10, t), 3, "a new target as it goes");
        assert_eq!(g.next(), Some(t + STEP), "on the same beat");
    }
}
