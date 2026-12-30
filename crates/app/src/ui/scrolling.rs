//! How everything that scrolls feels: it stops at its ends, and goes one way
//! at a time.
//!
//! egui lets a trackpad scroll past the end and spring back, and gives every
//! bit of a finger's sideways drift to what scrolls both ways (the tree and
//! the grid), so scrolling down also slid them left and right.
//!
//! Written by Claude.

use eframe::egui::{self, Event, MouseWheelSource, TouchPhase, Vec2};

/// Seconds without scrolling after which the next is a new scroll.
const NEW_AFTER: f64 = 0.3;
/// How much of the scrolling so far still counts at each new event.
const KEEP: f32 = 0.8;
/// How many times further the other way has to go to change over.
const CHANGE_OVER: f32 = 2.0;

/// Keeps each scroll going up and down, or sideways, by where it mostly goes.
/// Turning clearly the other way changes it over. Used from
/// `eframe::App::raw_input_hook`, before egui reads the frame's input.
#[derive(Debug, Default)]
pub(crate) struct OneWay {
    /// How far the latest events went each way, older ones counting less.
    recent: Vec2,
    /// Whether this scroll goes sideways. `None` before it starts.
    sideways: Option<bool>,
    /// When the last event came, in egui's seconds.
    last: f64,
}

impl OneWay {
    /// Take the drift out of the scrolling in `events`, a frame's at `time`.
    pub(crate) fn apply(&mut self, events: &mut [Event], time: f64) {
        for event in events {
            let Event::MouseWheel {
                delta,
                phase,
                source,
                ..
            } = event
            else {
                continue;
            };
            // After a swipe the system scrolls on by itself: the same scroll.
            let coasting = *source == MouseWheelSource::Momentum;
            let starts = *phase == TouchPhase::Start && !coasting;
            if starts || time - self.last > NEW_AFTER {
                self.recent = Vec2::ZERO;
                self.sideways = None;
            }
            self.last = time;
            if *delta == Vec2::ZERO {
                continue;
            }
            self.recent = self.recent * KEEP + delta.abs();
            let Vec2 { x, y } = self.recent;
            let sideways = match self.sideways {
                Some(now) if coasting => now,
                Some(true) => y <= x * CHANGE_OVER,
                Some(false) => x > y * CHANGE_OVER,
                None => x > y,
            };
            self.sideways = Some(sideways);
            if sideways {
                delta.y = 0.0;
            } else {
                delta.x = 0.0;
            }
        }
    }
}

/// Stop at the end of what scrolls instead of bouncing. Called each frame, and
/// does something only the first time.
pub(crate) fn stop_at_ends(ctx: &egui::Context) {
    if ctx.global_style().spacing.scroll.kinetic.rubber_band {
        ctx.all_styles_mut(|style| style.spacing.scroll.kinetic.rubber_band = false);
    }
}

/// Bars that take room of their own, so it shows that there's more.
pub(crate) fn solid_bars() -> egui::style::ScrollStyle {
    let mut style = egui::style::ScrollStyle::solid();
    style.kinetic.rubber_band = false;
    style
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;
    use eframe::egui::vec2;

    fn event(delta: Vec2, phase: TouchPhase, source: MouseWheelSource) -> Event {
        Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase,
            source,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// What's left of one event at `time`.
    fn after(way: &mut OneWay, time: f64, mut event: Event) -> Vec2 {
        way.apply(std::slice::from_mut(&mut event), time);
        match event {
            Event::MouseWheel { delta, .. } => delta,
            other => panic!("{other:?}"),
        }
    }

    fn finger(way: &mut OneWay, time: f64, x: f32, y: f32) -> Vec2 {
        let moved = event(vec2(x, y), TouchPhase::Move, MouseWheelSource::Trackpad);
        after(way, time, moved)
    }

    #[test]
    fn drift_is_left_out_until_the_finger_clearly_turns() {
        let mut way = OneWay::default();
        assert_eq!(finger(&mut way, 1.0, 2.0, 9.0), vec2(0.0, 9.0));
        // Slowing down, with more drift than scroll for a moment.
        assert_eq!(finger(&mut way, 1.02, 3.0, 1.0), vec2(0.0, 1.0));
        // Turning sideways and staying there changes it over.
        let turned: Vec<Vec2> = (0..12)
            .map(|i| finger(&mut way, 1.04 + f64::from(i) * 0.02, 9.0, 1.0))
            .collect();
        assert_eq!(turned[0], vec2(0.0, 1.0));
        assert_eq!(turned[11], vec2(9.0, 0.0));
    }

    #[test]
    fn a_new_scroll_picks_its_own_way_but_coasting_keeps_it() {
        let mut way = OneWay::default();
        assert_eq!(finger(&mut way, 1.0, 1.0, 9.0), vec2(0.0, 9.0));
        let coast = |phase| event(vec2(30.0, 1.0), phase, MouseWheelSource::Momentum);
        for (time, phase) in [(1.05, TouchPhase::Start), (1.1, TouchPhase::Move)] {
            assert_eq!(after(&mut way, time, coast(phase)), vec2(0.0, 1.0));
        }
        let start = event(Vec2::ZERO, TouchPhase::Start, MouseWheelSource::Trackpad);
        after(&mut way, 1.15, start);
        assert_eq!(finger(&mut way, 1.16, 9.0, 1.0), vec2(9.0, 0.0));
        // Also with no start sent, after a pause.
        assert_eq!(finger(&mut way, 2.0, 1.0, 9.0), vec2(0.0, 9.0));
    }

    #[test]
    fn a_mouse_wheel_is_left_as_it_is() {
        let mut way = OneWay::default();
        for delta in [vec2(0.0, -3.0), vec2(0.0, 1.0)] {
            let turned = event(delta, TouchPhase::Move, MouseWheelSource::Wheel);
            assert_eq!(after(&mut way, 1.0, turned), delta);
        }
    }
}
