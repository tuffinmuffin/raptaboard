//! Game controllers, as WPILib 2027 robot code logs them with
//! `telemetry.log("Driver", controller)`: a table whose `.type` is
//! `HID:Xbox`, `HID:DualSense` and so on ([`TYPES`]), with a boolean for each
//! button, a number from -1 to 1 for each stick's axis and from 0 to 1 for
//! each trigger.
//!
//! Each type names its buttons as they're printed on it: the bottom one of
//! the four on the right is an Xbox's `A`, a DualSense's `Cross` and a
//! Switch Pro's `B`. Here a button is known by where it is ([`Button`]), so
//! one picture can show every type, and [`Pad::name`] gives the type's own
//! name for it. Buttons with no place on that picture (paddles, touchpads)
//! are [`Pad::others`].
//!
//! A plain `Joystick` or `GenericHID` logs nothing, and 2026's controllers
//! aren't published.

use std::collections::HashMap;

use nt4::Value;

/// The `.type`s of WPILib's controllers.
pub const TYPES: [&str; 12] = [
    "HID:Xbox",
    "HID:Gamepad",
    "HID:DualSense",
    "HID:DualSenseEdge",
    "HID:DualShock4",
    "HID:GameCube",
    "HID:LogitechF310",
    "HID:Steam",
    "HID:Switch2GC",
    "HID:Switch2Pro",
    "HID:SwitchN64",
    "HID:SwitchPro",
];

/// A button, by where it is on an Xbox controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// The bottom one of the four on the right.
    FaceDown,
    /// The right one of the four.
    FaceRight,
    /// The left one of the four.
    FaceLeft,
    /// The top one of the four.
    FaceUp,
    /// The small one left of the middle.
    Back,
    /// The one in the middle.
    Guide,
    /// The small one right of the middle.
    Start,
    /// The left stick, pressed in.
    LeftStick,
    /// The right stick, pressed in.
    RightStick,
    /// The left shoulder button, above the trigger.
    LeftBumper,
    /// The right shoulder button, above the trigger.
    RightBumper,
    /// The directional pad, up.
    DpadUp,
    /// The directional pad, down.
    DpadDown,
    /// The directional pad, left.
    DpadLeft,
    /// The directional pad, right.
    DpadRight,
}

impl Button {
    /// Every button, in the order [`names`] gives them.
    pub const ALL: [Button; 15] = [
        Button::FaceDown,
        Button::FaceRight,
        Button::FaceLeft,
        Button::FaceUp,
        Button::Back,
        Button::Guide,
        Button::Start,
        Button::LeftStick,
        Button::RightStick,
        Button::LeftBumper,
        Button::RightBumper,
        Button::DpadUp,
        Button::DpadDown,
        Button::DpadLeft,
        Button::DpadRight,
    ];

    /// The button robot code calls `name`: WPILib's `Gamepad` names in small
    /// letters, `face_down` or `left_bumper`.
    ///
    /// ```
    /// use raptaboard::types::hid::Button;
    /// assert_eq!(Button::named("face_down"), Some(Button::FaceDown));
    /// assert_eq!(Button::named("dpad_left"), Some(Button::DpadLeft));
    /// assert_eq!(Button::named("A"), None);
    /// ```
    pub fn named(name: &str) -> Option<Button> {
        const NAMES: [&str; 15] = [
            "face_down",
            "face_right",
            "face_left",
            "face_up",
            "back",
            "guide",
            "start",
            "left_stick",
            "right_stick",
            "left_bumper",
            "right_bumper",
            "dpad_up",
            "dpad_down",
            "dpad_left",
            "dpad_right",
        ];
        let at = NAMES.iter().position(|n| *n == name)?;
        Some(Button::ALL[at])
    }
}

/// Something on a controller that can be pointed out: a button, a stick to
/// move or a trigger to pull.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A button, or a stick pressed in.
    Button(Button),
    /// A stick to move, the right one or the left.
    Stick {
        /// The right one.
        right: bool,
    },
    /// A trigger to pull, the right one or the left.
    Trigger {
        /// The right one.
        right: bool,
    },
}

impl Input {
    /// The one with this name: a button's, as [`Button::named`] takes it, or a
    /// stick's or trigger's.
    ///
    /// ```
    /// use raptaboard::types::hid::{Button, Input};
    /// assert_eq!(Input::named("left_stick"), Some(Input::Button(Button::LeftStick)));
    /// assert_eq!(Input::named("left_stick_move"), Some(Input::Stick { right: false }));
    /// assert_eq!(Input::named("right_trigger"), Some(Input::Trigger { right: true }));
    /// ```
    pub fn named(name: &str) -> Option<Input> {
        Some(match name {
            "left_stick_move" => Input::Stick { right: false },
            "right_stick_move" => Input::Stick { right: true },
            "left_trigger" => Input::Trigger { right: false },
            "right_trigger" => Input::Trigger { right: true },
            _ => Input::Button(Button::named(name)?),
        })
    }
}

/// How a type of controller names its topics; an empty name is one it
/// doesn't have.
struct Names {
    /// The first eleven of [`Button::ALL`]: all but the directional pad,
    /// which every type names the same.
    buttons: [&'static str; 11],
    /// The right stick's axes, x then y (the left's are always `LeftX` and
    /// `LeftY`).
    right: [&'static str; 2],
    /// The triggers, left then right.
    triggers: [&'static str; 2],
}

const RIGHT: [&str; 2] = ["RightX", "RightY"];
const C_STICK: [&str; 2] = ["CStickX", "CStickY"];

/// The names the controller whose `.type` is `ty` uses. One not known yet
/// is read as WPILib's `Gamepad`.
#[rustfmt::skip]
fn names(ty: &str) -> Names {
    let sticks = ["LeftStick", "RightStick", "LeftBumper", "RightBumper"];
    let [l3, r3, lb, rb] = sticks;
    let (buttons, right, triggers) = match ty {
        "HID:Xbox" => (["A", "B", "X", "Y", "View", "Xbox", "Menu", l3, r3, lb, rb], RIGHT, ["LeftTrigger", "RightTrigger"]),
        "HID:LogitechF310" => (["A", "B", "X", "Y", "Back", "Logitech", "Start", l3, r3, lb, rb], RIGHT, ["LeftTrigger", "RightTrigger"]),
        "HID:Steam" => (["A", "B", "X", "Y", "View", "Steam", "Menu", l3, r3, lb, rb], RIGHT, ["LeftTrigger", "RightTrigger"]),
        "HID:DualSense" | "HID:DualSenseEdge" => (["Cross", "Circle", "Square", "Triangle", "Create", "PS", "Options", "L3", "R3", "L1", "R1"], RIGHT, ["L2", "R2"]),
        "HID:DualShock4" => (["Cross", "Circle", "Square", "Triangle", "Share", "PS", "Options", "L3", "R3", "L1", "R1"], RIGHT, ["L2", "R2"]),
        "HID:SwitchPro" | "HID:Switch2Pro" => (["B", "A", "Y", "X", "Minus", "Home", "Plus", l3, r3, "L", "R"], RIGHT, ["ZL", "ZR"]),
        "HID:GameCube" => (["A", "X", "B", "Y", "", "", "Start", "", "", "", "Z"], C_STICK, ["LTrigger", "RTrigger"]),
        "HID:Switch2GC" => (["A", "X", "B", "Y", "Capture", "Home", "Start", "", "", "ZL", "Z"], C_STICK, ["LTrigger", "RTrigger"]),
        "HID:SwitchN64" => (["A", "B", "CLeft", "CUp", "Capture", "Home", "Start", "", "", "L", "R"], ["", ""], ["ZAxis", "ZR"]),
        _ => (["FaceDown", "FaceRight", "FaceLeft", "FaceUp", "Back", "Guide", "Start", l3, r3, lb, rb], RIGHT, ["LeftTrigger", "RightTrigger"]),
    };
    Names { buttons, right, triggers }
}

/// A controller, as its table says it's held now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pad {
    /// Its `.type`: `HID:Xbox`.
    pub ty: String,
    /// The buttons pressed, of those with a place ([`Button`]).
    pub pressed: Vec<Button>,
    /// The left stick, x (right is positive) then y (**down**, or back, is
    /// positive), each -1 to 1.
    pub left: [f64; 2],
    /// The right stick, the same way; `None` on a controller without one.
    pub right: Option<[f64; 2]>,
    /// How far the triggers are pulled, left then right, 0 to 1.
    pub triggers: [f64; 2],
    /// Every other button it has, and whether it's pressed, by name.
    pub others: Vec<(String, bool)>,
}

impl Pad {
    /// What this type of controller calls `button`; empty if it doesn't
    /// have it.
    ///
    /// ```
    /// use raptaboard::types::hid::{Button, Pad};
    /// let pad = Pad { ty: "HID:DualSense".into(), ..Pad::default() };
    /// assert_eq!(pad.name(Button::FaceDown), "Cross");
    /// assert_eq!(pad.name(Button::DpadUp), "DpadUp");
    /// ```
    pub fn name(&self, button: Button) -> &'static str {
        match button {
            Button::DpadUp => "DpadUp",
            Button::DpadDown => "DpadDown",
            Button::DpadLeft => "DpadLeft",
            Button::DpadRight => "DpadRight",
            // The rest are first in `ALL`, in the names' order.
            _ => names(&self.ty).buttons[button as usize],
        }
    }

    /// What this type of controller calls its triggers, left then right.
    pub fn trigger_names(&self) -> [&'static str; 2] {
        names(&self.ty).triggers
    }

    /// The names of every button pressed: the ones with a place, then the
    /// others.
    pub fn pressed_names(&self) -> Vec<&str> {
        let placed = self.pressed.iter().map(|b| self.name(*b));
        let others = self.others.iter().filter(|(_, on)| *on);
        placed.chain(others.map(|(n, _)| n.as_str())).collect()
    }
}

/// The topics a controller's table at `table` has, of the server's `topics`
/// (their full names).
pub fn pad_topics<'a>(table: &str, topics: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    topics
        .into_iter()
        .filter(|t| t.strip_prefix(table).is_some_and(|n| n.starts_with('/')))
        .map(str::to_owned)
        .collect()
}

/// The controller in `table`, from the server's `values` (which need its
/// [`pad_topics`]); `None` until its left stick, which every type has, has
/// arrived.
///
/// ```
/// use std::collections::HashMap;
/// use nt4::Value;
/// use raptaboard::types::hid::{read_pad, Button};
/// let (ty, x, a) = (Value::String("HID:Xbox".into()), Value::Double(0.5), Value::Boolean(true));
/// let values = HashMap::from([("/D/.type", &ty), ("/D/LeftX", &x), ("/D/A", &a)]);
/// let pad = read_pad("/D", &values).unwrap();
/// assert_eq!(pad.left, [0.5, 0.0]);
/// assert_eq!(pad.pressed, [Button::FaceDown]);
/// ```
pub fn read_pad(table: &str, values: &HashMap<&str, &Value>) -> Option<Pad> {
    let get = |name: &str| values.get(format!("{table}/{name}").as_str()).copied();
    let number = |name: &str| match get(name) {
        Some(Value::Double(n)) if n.is_finite() => Some(*n),
        Some(Value::Float(n)) if n.is_finite() => Some(f64::from(*n)),
        _ => None,
    };
    let axis = |name: &str| number(name).unwrap_or(0.0).clamp(-1.0, 1.0);
    number("LeftX")?;
    let ty = match get(".type") {
        Some(Value::String(ty)) => ty.clone(),
        _ => String::new(),
    };
    let names = names(&ty);
    let mut pad = Pad {
        ty,
        left: ["LeftX", "LeftY"].map(axis),
        right: names
            .right
            .iter()
            .all(|n| !n.is_empty())
            .then(|| names.right.map(axis)),
        triggers: names.triggers.map(|n| axis(n).max(0.0)),
        ..Pad::default()
    };
    let is_on = |name: &str| matches!(get(name), Some(Value::Boolean(true)));
    pad.pressed = Button::ALL
        .into_iter()
        .filter(|b| is_on(pad.name(*b)))
        .collect();
    let mut others: Vec<(String, bool)> = values
        .iter()
        .filter_map(|(topic, value)| {
            let name = topic.strip_prefix(table)?.strip_prefix('/')?;
            let Value::Boolean(on) = value else {
                return None;
            };
            let placed = Button::ALL.into_iter().any(|b| pad.name(b) == name);
            (!placed && !name.contains('/')).then(|| (name.to_owned(), *on))
        })
        .collect();
    others.sort();
    pad.others = others;
    Some(pad)
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    fn read(ty: &str, parts: &[(&str, Value)]) -> Option<Pad> {
        let mut owned: Vec<(String, Value)> = parts
            .iter()
            .map(|(n, v)| (format!("/P/{n}"), v.clone()))
            .collect();
        owned.push(("/P/.type".into(), Value::String(ty.into())));
        let values = owned.iter().map(|(n, v)| (n.as_str(), v)).collect();
        read_pad("/P", &values)
    }

    #[test]
    fn the_bottom_button_is_the_same_place_on_every_controller() {
        for (ty, name) in [
            ("HID:Xbox", "A"),
            ("HID:Gamepad", "FaceDown"),
            ("HID:DualShock4", "Cross"),
            ("HID:SwitchPro", "B"),
            ("HID:GameCube", "A"),
            ("HID:NotMadeYet", "FaceDown"),
        ] {
            let pressed = [("LeftX", Value::Double(0.0)), (name, Value::Boolean(true))];
            let pad = read(ty, &pressed).unwrap();
            assert_eq!(pad.pressed, [Button::FaceDown], "{ty}");
            assert_eq!(pad.pressed_names(), [name], "{ty}");
        }
    }

    #[test]
    fn every_type_names_each_button_once() {
        for ty in TYPES {
            let pad = Pad {
                ty: ty.into(),
                ..Pad::default()
            };
            let named = Button::ALL.map(|b| pad.name(b));
            let mut seen: Vec<&str> = named.into_iter().filter(|n| !n.is_empty()).collect();
            let count = seen.len();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), count, "{ty}");
        }
    }

    #[test]
    fn sticks_and_triggers_read_by_each_types_names() {
        let gamecube = [
            ("LeftX", Value::Double(-1.5)),
            ("CStickY", Value::Double(0.5)),
            ("RTrigger", Value::Double(0.75)),
            ("L", Value::Boolean(true)),
        ];
        let pad = read("HID:GameCube", &gamecube).unwrap();
        assert_eq!(pad.left, [-1.0, 0.0], "kept in range");
        assert_eq!(pad.right, Some([0.0, 0.5]));
        assert_eq!(pad.triggers, [0.0, 0.75]);
        // Its trigger's click has no place of its own.
        assert_eq!(pad.others, [("L".to_string(), true)]);
        assert_eq!(pad.pressed_names(), ["L"]);
        let n64 = read("HID:SwitchN64", &[("LeftX", Value::Double(0.0))]).unwrap();
        assert_eq!(n64.right, None);
        // Nothing published yet.
        assert_eq!(read("HID:Xbox", &[]), None);
    }

    #[test]
    fn only_the_tables_own_topics_are_asked_for() {
        let all = [
            "/T/Driver/A",
            "/T/Driver2/A",
            "/T/Driver/.type",
            "/T/Driver",
        ];
        assert_eq!(
            pad_topics("/T/Driver", all),
            ["/T/Driver/A", "/T/Driver/.type"]
        );
    }
}
