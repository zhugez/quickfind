use std::time::{Duration, Instant};

fn lerp(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress.clamp(0.0, 1.0)
}

fn ease_out_cubic(progress: f32) -> f32 {
    let remaining = 1.0 - progress.clamp(0.0, 1.0);
    1.0 - remaining * remaining * remaining
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point2 {
    pub x: f32,
    pub y: f32,
}

impl Point2 {
    fn lerp(self, to: Self, progress: f32) -> Self {
        Self {
            x: lerp(self.x, to.x, progress),
            y: lerp(self.y, to.y, progress),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Transition {
    from: Point2,
    to: Point2,
    started: Instant,
    duration: Duration,
}

impl Transition {
    pub fn new(value: Point2) -> Self {
        Self {
            from: value,
            to: value,
            started: Instant::now(),
            duration: Duration::ZERO,
        }
    }

    pub fn target(&self) -> Point2 {
        self.to
    }

    pub fn retarget(&mut self, now: Instant, to: Point2, duration: Duration, reduced_motion: bool) {
        self.from = self.sample(now);
        self.to = to;
        self.started = now;
        self.duration = if reduced_motion {
            Duration::ZERO
        } else {
            duration
        };
    }

    pub fn sample(&self, now: Instant) -> Point2 {
        if self.duration.is_zero() {
            return self.to;
        }
        let progress =
            now.saturating_duration_since(self.started).as_secs_f32() / self.duration.as_secs_f32();
        self.from.lerp(self.to, ease_out_cubic(progress))
    }

    pub fn snap_to(&mut self, value: Point2, now: Instant) {
        self.from = value;
        self.to = value;
        self.started = now;
        self.duration = Duration::ZERO;
    }

    pub fn is_active(&self, now: Instant) -> bool {
        !self.duration.is_zero() && now.saturating_duration_since(self.started) < self.duration
    }

    pub fn advance(&self, now: Instant) -> (Point2, bool) {
        (self.sample(now), self.is_active(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_scalars_and_vectors_with_clamped_progress() {
        assert_eq!(lerp(2.0, 8.0, -1.0), 2.0);
        assert_eq!(lerp(2.0, 8.0, 2.0), 8.0);
        assert_eq!(
            Point2 { x: 0.0, y: 10.0 }.lerp(Point2 { x: 10.0, y: 0.0 }, 0.5),
            Point2 { x: 5.0, y: 5.0 }
        );
    }

    #[test]
    fn elapsed_time_is_frame_interval_independent_and_retargeting_is_continuous() {
        let start = Instant::now();
        let target = Point2 { x: 100.0, y: 200.0 };
        let mut transition = Transition::new(Point2::default());
        transition.retarget(start, target, Duration::from_millis(200), false);
        let halfway = start + Duration::from_millis(100);
        let same_time = transition.sample(halfway);
        let mut previous = Point2::default();
        for ms in [20, 45, 75, 100] {
            let sample = transition.sample(start + Duration::from_millis(ms));
            assert!(sample.x >= previous.x && sample.y >= previous.y);
            previous = sample;
        }
        assert_eq!(previous, same_time);
        assert!(same_time.x > 0.0 && same_time.y > 0.0);
        transition.retarget(
            halfway,
            Point2::default(),
            Duration::from_millis(100),
            false,
        );
        assert_eq!(transition.sample(halfway), same_time);
        assert!(transition.is_active(halfway + Duration::from_millis(50)));
        let (end, active) = transition.advance(halfway + Duration::from_millis(100));
        assert_eq!(end, Point2::default());
        assert!(!active);
    }

    #[test]
    fn snapping_during_motion_cancels_it_and_reopening_starts_at_actual_bounds() {
        let now = Instant::now();
        let mut transition = Transition::new(Point2 { x: 580.0, y: 52.0 });
        let target = Point2 { x: 580.0, y: 400.0 };
        transition.retarget(now, target, Duration::from_millis(180), false);
        let halfway = now + Duration::from_millis(90);
        assert!(transition.is_active(halfway));
        transition.snap_to(target, halfway);
        assert_eq!(transition.advance(halfway), (target, false));
        assert_eq!(
            transition.advance(halfway + Duration::from_secs(1)),
            (target, false)
        );
        let actual = Point2 { x: 580.0, y: 120.0 };
        transition.snap_to(actual, halfway);
        transition.retarget(halfway, target, Duration::from_millis(180), false);
        assert_eq!(transition.sample(halfway), actual);
        transition.retarget(halfway, actual, Duration::ZERO, false);
        assert_eq!(transition.advance(halfway), (actual, false));
    }

    #[test]
    fn reduced_motion_completes_immediately() {
        let now = Instant::now();
        let mut transition = Transition::new(Point2 { x: 0.0, y: 52.0 });
        let target = Point2 { x: 580.0, y: 196.0 };
        transition.retarget(now, target, Duration::from_millis(180), true);
        assert_eq!(transition.advance(now), (target, false));
    }
}
