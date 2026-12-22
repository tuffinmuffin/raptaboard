//! A Stream Deck plugin with keys of its own, for the book's guide
//! (`book/src/plugins/stream-deck.md`): each key it covers writes its number
//! to the widget's topic, like picking an arm's level. The key whose number
//! the topic holds is lit, so a driver sees what the robot has, and the key
//! held down is outlined.

use raptaboard_plugin::prelude::*;

const LIT: Color = Color {
    r: 60,
    g: 210,
    b: 100,
    a: 255,
};
const UNLIT: Color = Color {
    r: 45,
    g: 48,
    b: 56,
    a: 255,
};
const HELD: Color = Color {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

/// The gap between keys' colors, in pixels.
const GAP: f32 = 6.0;

#[derive(Default)]
struct Picker {
    /// The key held down now.
    held: Option<DeckKey>,
}

/// What key `index` says: its name from the setting, or its number.
fn label(names: &str, index: usize) -> String {
    match names.split(',').nth(index).map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => index.to_string(),
    }
}

// ANCHOR: draw
/// One key: its color, its label, and an outline while it's held.
fn draw_key(picture: &mut Picture, key: &DeckKey, size: Size, label: &str, lit: bool, held: bool) {
    let (min, max) = key.area(size);
    let height = max.y - min.y;
    picture.shape(Shape::Rect(Rect {
        min: Point {
            x: min.x + GAP,
            y: min.y + GAP,
        },
        max: Point {
            x: max.x - GAP,
            y: max.y - GAP,
        },
        corner_radius: 10.0,
        fill: Some(if lit { LIT } else { UNLIT }),
        stroke: held.then_some(Stroke {
            width: 5.0,
            color: HELD,
        }),
    }));
    let text_size = height * 0.25;
    picture.text(Text {
        pos: Point {
            x: (min.x + max.x) / 2.0,
            y: (min.y + max.y - text_size * 1.2) / 2.0,
        },
        text: label.to_string(),
        size: text_size,
        color: if lit { color(0, 0, 0) } else { HELD },
        align: Align::Center,
        max_width: None,
        monospace: false,
    });
}
// ANCHOR_END: draw

// ANCHOR: widget
impl Widget for Picker {
    fn subscriptions(&self) -> Vec<Subscription> {
        vec![Subscription::Bound]
    }

    fn render(&mut self, frame: FrameInfo) -> Picture {
        let mut picture = Picture::empty();
        let value = number(&host::get(""));
        let keys = deck_keys();
        if keys.is_empty() {
            picture.text(centered_text(&frame, "Put me on a Deck tab", 14.0));
            return picture;
        }
        let names = property_string("names", "");
        for key in &keys {
            let lit = value == Some(key.index() as f64);
            let held = self.held == Some(*key);
            draw_key(
                &mut picture,
                key,
                frame.size,
                &label(&names, key.index()),
                lit,
                held,
            );
        }
        picture.summary = Some(match value {
            Some(n) => format!("Picked {}", label(&names, n as usize)),
            None => "Nothing picked".to_string(),
        });
        picture
    }

    fn on_input(&mut self, event: Input) {
        match event {
            Input::KeyDown(key) => {
                if let Some(key) = deck_key(&key.name) {
                    self.held = Some(key);
                    let picked = NtValue::Int(key.index() as i64);
                    if let Err(why) = host::publish("", &picked) {
                        host::log(&why);
                    }
                }
            }
            Input::KeyUp(key) if deck_key(&key.name) == self.held => self.held = None,
            _ => {}
        }
    }
}

raptaboard_plugin::widget!(Picker);
// ANCHOR_END: widget

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn keys_say_their_names_or_their_numbers() {
        assert_eq!(label("Low, Mid,,High", 1), "Mid");
        assert_eq!(label("Low, Mid,,High", 2), "2");
        assert_eq!(label("Low", 5), "5");
        assert_eq!(label("", 0), "0");
    }
}
