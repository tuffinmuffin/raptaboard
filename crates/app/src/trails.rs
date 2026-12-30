//! Where the robot has been, for a Field's trail (no egui here).
//!
//! The NT client keeps only a topic's newest value, so the app records the
//! robot's poses here, for every Field with a trail, on hidden tabs too: a
//! trail is there when its tab is opened after autonomous.
//!
//! Only the time the robot is enabled counts. The trail stays as it was once
//! the robot is disabled, to look at, and starts again the next time it's
//! enabled. With no word of whether it's enabled, it's always recorded.
//!
//! Points are in the coordinates robot code sent them in; the Field turns
//! them into its own as it does the robot's pose.
//!
//! Written by Claude.

use std::collections::{HashMap, VecDeque};

use crate::traces::SeriesKey;

/// The robot has to move this far (meters) for another point.
const STEP_M: f64 = 0.03;
/// A step shorter than this (meters) is never a jump.
const LEAST_JUMP_M: f64 = 0.75;
/// Faster than this (meters a second), it's the pose that was changed, not
/// the robot that drove there.
const FASTEST_M_S: f64 = 10.0;
/// The longest time (seconds) a step counts as taking: a robot standing
/// still sends nothing, so a reset after that would look like a slow drive.
const LONGEST_STEP_S: f64 = 0.25;
/// The most points kept for a trail.
const MAX_POINTS: usize = 12_000;

/// A place on a trail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Seconds before the trail's end (0 or less).
    pub age: f64,
    /// Meters along the field.
    pub x: f64,
    /// Meters across the field.
    pub y: f64,
    /// Whether the pose jumped here (a reset, or a correction from vision),
    /// so there's no line from the point before.
    pub jumped: bool,
}

#[derive(Debug, Default)]
struct Trail {
    /// Time (local clock, microseconds) and place, oldest first. `age` is
    /// worked out when it's read.
    points: VecDeque<(i64, Point)>,
    /// The newest pose, kept as a point or not.
    last: Option<(i64, f64, f64)>,
    /// The time the trail ends: now, or when the robot was disabled.
    end_us: i64,
    keep_s: f64,
    /// Wanted since the last [`Trails::finish_frame`].
    used: bool,
}

/// The trails of every Field that wants one.
///
/// ```
/// use raptaboard::{traces::SeriesKey, trails::Trails};
/// let key = SeriesKey { topic: "/Drive/Pose".into(), field: None };
/// let mut trails = Trails::default();
/// trails.robot(Some(true));
/// trails.want(&key, 10.0);
/// trails.record(&key, 1_000_000, 0.0, 0.0);
/// trails.record(&key, 1_100_000, 0.2, 0.0);
/// trails.finish_frame(1_100_000);
/// let places: Vec<f64> = trails.points(&key, 10.0).iter().map(|p| p.x).collect();
/// assert_eq!(places, [0.0, 0.2]);
/// ```
#[derive(Debug, Default)]
pub struct Trails {
    trails: HashMap<SeriesKey, Trail>,
    /// Whether the robot is enabled, as last heard.
    enabled: Option<bool>,
}

impl Trails {
    /// Say whether the robot is enabled, once a frame before recording;
    /// `None` when that isn't known, which changes nothing (a lost
    /// connection doesn't start the trail again). Every trail starts again
    /// when a disabled robot is enabled.
    pub fn robot(&mut self, enabled: Option<bool>) {
        if enabled == Some(true) && self.enabled == Some(false) {
            self.trails.values_mut().for_each(Trail::clear);
        }
        self.enabled = enabled.or(self.enabled);
    }

    fn recording(&self) -> bool {
        self.enabled != Some(false)
    }

    /// Keep the last `seconds` of `key`. Call it each frame.
    pub fn want(&mut self, key: &SeriesKey, seconds: f64) {
        let trail = self.trails.entry(key.clone()).or_default();
        if !std::mem::replace(&mut trail.used, true) {
            trail.keep_s = 0.0;
        }
        trail.keep_s = trail.keep_s.max(seconds);
    }

    /// Whether nothing is recorded for `key` yet.
    pub fn is_empty(&self, key: &SeriesKey) -> bool {
        self.trails.get(key).is_none_or(|t| t.points.is_empty())
    }

    /// The robot was at `x`, `y` (meters) at `time_us` (local clock,
    /// microseconds). Ignored while it's disabled, if `key` isn't wanted, or
    /// if the time isn't newer than the last.
    pub fn record(&mut self, key: &SeriesKey, time_us: i64, x: f64, y: f64) {
        if !self.recording() || !x.is_finite() || !y.is_finite() {
            return;
        }
        let Some(trail) = self.trails.get_mut(key) else {
            return;
        };
        let mut jumped = false;
        if let Some((before_us, bx, by)) = trail.last {
            if time_us <= before_us {
                return;
            }
            let took = ((time_us - before_us) as f64 / 1e6).min(LONGEST_STEP_S);
            jumped = (x - bx).hypot(y - by) > (FASTEST_M_S * took).max(LEAST_JUMP_M);
        }
        trail.last = Some((time_us, x, y));
        let moved = trail
            .points
            .back()
            .is_none_or(|(_, p)| (x - p.x).hypot(y - p.y) >= STEP_M);
        if moved {
            let point = Point {
                age: 0.0,
                x,
                y,
                jumped,
            };
            trail.points.push_back((time_us, point));
            if trail.points.len() > MAX_POINTS {
                trail.points.pop_front();
            }
        }
    }

    /// The last `seconds` of `key`'s trail, oldest first.
    pub fn points(&self, key: &SeriesKey, seconds: f64) -> Vec<Point> {
        let Some(trail) = self.trails.get(key) else {
            return Vec::new();
        };
        trail
            .points
            .iter()
            .map(|&(t, p)| Point {
                age: ((t - trail.end_us) as f64 / 1e6).min(0.0),
                ..p
            })
            .filter(|p| p.age >= -seconds)
            .collect()
    }

    /// Start `key`'s trail again from where the robot is.
    pub fn clear(&mut self, key: &SeriesKey) {
        if let Some(trail) = self.trails.get_mut(key) {
            trail.clear();
        }
    }

    /// Call once a frame after recording: forgets trails nothing wanted, and
    /// points older than wanted at `now_us`.
    pub fn finish_frame(&mut self, now_us: i64) {
        self.trails.retain(|_, t| std::mem::take(&mut t.used));
        if !self.recording() {
            return;
        }
        for trail in self.trails.values_mut() {
            trail.end_us = now_us;
            let oldest = now_us - (trail.keep_s * 1e6) as i64;
            while trail.points.front().is_some_and(|(t, _)| *t < oldest) {
                trail.points.pop_front();
            }
        }
    }
}

impl Trail {
    fn clear(&mut self) {
        self.points.clear();
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    const S: i64 = 1_000_000;

    fn key() -> SeriesKey {
        SeriesKey {
            topic: "/Drive/Pose".into(),
            field: None,
        }
    }

    /// Trails with the robot `enabled`, wanting 10 s.
    fn trails(enabled: Option<bool>) -> Trails {
        let mut trails = Trails::default();
        trails.robot(enabled);
        trails.want(&key(), 10.0);
        trails
    }

    fn xs(trails: &Trails) -> Vec<f64> {
        trails.points(&key(), 10.0).iter().map(|p| p.x).collect()
    }

    #[test]
    fn a_trail_waits_for_enable_stays_after_disable_and_starts_again() {
        let mut t = trails(Some(false));
        t.record(&key(), S, 0.0, 0.0);
        assert!(t.is_empty(&key()), "disabled");
        t.robot(Some(true));
        t.record(&key(), 2 * S, 1.0, 0.0);
        t.record(&key(), 2 * S + S / 5, 1.5, 0.0);
        t.finish_frame(2 * S + S / 5);
        // Disabled: it stays, however long, and carrying the robot adds nothing.
        t.robot(Some(false));
        t.want(&key(), 10.0);
        t.record(&key(), 50 * S, 1.6, 0.0);
        t.finish_frame(100 * S);
        assert_eq!(xs(&t), [1.0, 1.5]);
        // The connection lost and back while enabled doesn't start it again.
        t.robot(Some(true));
        assert!(t.is_empty(&key()), "a new enable");
        t.want(&key(), 10.0);
        t.record(&key(), 101 * S, 2.0, 0.0);
        t.robot(None);
        t.robot(Some(true));
        t.finish_frame(101 * S);
        assert_eq!(xs(&t), [2.0]);
    }

    #[test]
    fn with_no_word_of_enabling_it_always_records() {
        let mut t = trails(None);
        t.record(&key(), S, 1.0, 0.0);
        t.finish_frame(S);
        assert_eq!(xs(&t), [1.0]);
    }

    #[test]
    fn a_reset_pose_is_a_jump_and_fast_driving_is_not() {
        let mut t = trails(Some(true));
        let jumped = |t: &Trails| t.points(&key(), 10.0).last().unwrap().jumped;
        t.record(&key(), S, 0.0, 0.0);
        // 5 m/s, sent ten times a second.
        t.record(&key(), S + S / 10, 0.5, 0.0);
        t.finish_frame(S + S / 10);
        assert!(!jumped(&t));
        // Standing still for 5 s, then the pose is reset 3 m away.
        t.want(&key(), 10.0);
        t.record(&key(), 6 * S, 3.5, 0.0);
        t.finish_frame(6 * S);
        assert!(jumped(&t));
        // Small corrections from vision are part of the line.
        t.want(&key(), 10.0);
        t.record(&key(), 6 * S + S / 50, 3.5, 0.3);
        t.finish_frame(6 * S + S / 50);
        assert!(!jumped(&t));
    }

    #[test]
    fn standing_still_adds_nothing_and_old_points_go() {
        let mut t = trails(Some(true));
        t.record(&key(), S, 0.0, 0.0);
        t.record(&key(), 2 * S, 0.01, 0.0);
        t.record(&key(), 3 * S, 0.1, 0.0);
        t.record(&key(), 4 * S, f64::NAN, 0.0);
        t.finish_frame(4 * S);
        assert_eq!(xs(&t), [0.0, 0.1]);
        let ages: Vec<f64> = t.points(&key(), 10.0).iter().map(|p| p.age).collect();
        assert_eq!(ages, [-3.0, -1.0]);
        assert_eq!(t.points(&key(), 2.0).len(), 1, "a shorter trail of it");
        t.want(&key(), 10.0);
        t.finish_frame(12 * S);
        assert_eq!(xs(&t), [0.1]);
        t.clear(&key());
        assert!(t.is_empty(&key()));
        // Wanted by nothing for a frame: forgotten.
        t.record(&key(), 13 * S, 0.5, 0.0);
        t.finish_frame(13 * S);
        t.record(&key(), 14 * S, 1.0, 0.0);
        assert!(xs(&t).is_empty());
    }
}
