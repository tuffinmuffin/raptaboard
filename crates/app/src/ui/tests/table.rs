//! The Table widget: CSV text and a struct array, scrolling, and what it says
//! with nothing to show.

// Tests written by Claude.

use super::*;
use crate::widgets::shared::props;

/// Every module's offset, as robot code might send it.
const OFFSETS: &str = "Module,Offset (rot),Last (rot),Result\n\
    Front left,0.1213,0.1209,ok\n\
    Front right,-0.3052,-0.3049,ok\n\
    Back left,0.4871,0.4412,\"moved, check it\"\n\
    Back right,-0.0127,-0.0131,ok";

/// A harness with one tab holding a Table of `topic`.
fn table_harness(robot: &Robot, topic: &str, ty: &str, size: (f64, f64)) -> Harness {
    let mut harness = harness_for(robot);
    put_table(&mut harness, topic, ty, size);
    harness
}

fn put_table(harness: &mut Harness, topic: &str, ty: &str, (width, height): (f64, f64)) {
    let at = LayoutRect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let mut view = widget("Table", topic, ty, at);
    view.title = "Offsets".into();
    let mut tab = Tab::new("Table");
    tab.grid_layout.containers.push(view);
    let app = harness.state_mut();
    app.layout = ElasticLayout {
        tabs: vec![tab],
        ..Default::default()
    };
    app.file.saved = app.layout.clone();
    app.history = History::new(&app.layout);
    app.current_tab = 0;
    settle(harness);
}

#[test]
fn csv_text_is_a_table_that_follows_the_topic() {
    let robot = Robot::start();
    let csv = robot._server.publish::<String>("/Test/offsets");
    csv.set(OFFSETS.into());
    let mut harness = table_harness(&robot, "/Test/offsets", "string", (512.0, 256.0));
    labelled_soon(
        &mut harness,
        "Offsets: 4 rows; Module, Offset (rot), Last (rot), Result; \
         Front left, 0.1213, 0.1209, ok; Front right, -0.3052, -0.3049, ok; \
         Back left, 0.4871, 0.4412, moved, check it; Back right, -0.0127, -0.0131, ok",
    );
    csv.set("Module,Offset\nFront left,1".into());
    labelled_soon(
        &mut harness,
        "Offsets: 1 row; Module, Offset; Front left, 1",
    );
    csv.set(String::new());
    labelled_soon(&mut harness, "Offsets: empty");
}

#[test]
fn a_struct_array_has_a_row_for_each() {
    let robot = Robot::start();
    let topic = "/Drive/modules";
    let mut harness = table_harness(&robot, topic, "struct:SwerveModuleState[]", (512.0, 256.0));
    labelled_soon(
        &mut harness,
        "Offsets: 2 rows; #, speed, angle.value; 0, 3, 0.1; 1, 4, 0.2",
    );
}

/// The text drawn that shows.
fn drawn(harness: &Harness) -> Vec<String> {
    fn texts(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) if clip.intersects(t.visual_bounding_rect()) => {
                out.push(t.galley.text().to_owned());
            }
            egui::Shape::Vec(all) => all.iter().for_each(|s| texts(s, clip, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        texts(&clipped.shape, clipped.clip_rect, &mut out);
    }
    out
}

/// Draw until `text` shows.
fn drawn_soon(harness: &mut Harness, text: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !drawn(harness).iter().any(|t| t == text) {
        assert!(
            Instant::now() < deadline,
            "no {text:?}: {:?}",
            drawn(harness)
        );
        settle(harness);
    }
}

/// The numbers of a long table's rows that show.
fn rows_drawn(harness: &Harness) -> Vec<usize> {
    let all = drawn(harness);
    let rows = all.iter().filter_map(|t| t.strip_prefix("row "));
    rows.filter_map(|n| n.parse().ok()).collect()
}

#[test]
fn a_long_table_scrolls_locked_too_and_draws_only_what_shows() {
    let robot = Robot::start();
    let rows: Vec<String> = (0..5000).map(|i| format!("row {i},{i}")).collect();
    let csv = robot._server.publish::<String>("/Test/long");
    csv.set(format!("Name,N\n{}", rows.join("\n")));
    let mut harness = table_harness(&robot, "/Test/long", "string", (256.0, 256.0));
    harness.state_mut().locked = true;
    drawn_soon(&mut harness, "row 0");
    let first = rows_drawn(&harness);
    assert!(first.contains(&0) && first.len() < 30, "{first:?}");
    drawn_soon(&mut harness, "Name");
    let over = harness.state().grid.area.min + egui::vec2(120.0, 150.0);
    harness.hover_at(over);
    harness.step();
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -1000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    settle(&mut harness);
    settle(&mut harness);
    let after = rows_drawn(&harness);
    assert!(!after.contains(&0) && after.len() < 30, "{after:?}");
    // The columns' names are still there.
    drawn_soon(&mut harness, "Name");
}

#[test]
fn text_and_struct_arrays_can_be_added_as_a_table() {
    for (ty, wanted) in [
        ("string", true),
        ("struct:ArmState[]", true),
        ("struct:ArmState", false),
        ("double", false),
    ] {
        let types = widgets::types_showing(ty);
        assert_eq!(types.contains(&"Table"), wanted, "{ty}");
    }
    assert_ne!(widgets::type_for_topic("string"), Some("Table"));
    assert_ne!(widgets::type_for_topic("struct:ArmState[]"), Some("Table"));
}

/// How many filled boxes of `color`, and how many lines, the window draws.
fn boxes_and_lines(harness: &Harness, color: egui::Color32) -> (usize, usize) {
    let shapes = harness.output().shapes.iter();
    shapes.fold((0, 0), |(boxes, lines), s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == color => (boxes + 1, lines),
        egui::Shape::LineSegment { .. } => (boxes, lines + 1),
        _ => (boxes, lines),
    })
}

#[test]
fn rows_and_columns_can_be_striped_with_lines_between() {
    let robot = Robot::start();
    let csv = robot._server.publish::<String>("/Test/offsets");
    csv.set(OFFSETS.into());
    let mut harness = table_harness(&robot, "/Test/offsets", "string", (512.0, 256.0));
    harness.state_mut().locked = true;
    drawn_soon(&mut harness, "Front left");
    let color = egui::Color32::from_rgb(1, 2, 3);
    let set = |harness: &mut Harness, rows: bool, columns: bool, grid: bool| {
        let app = harness.state_mut();
        let props = &mut app.layout.tabs[0].grid_layout.containers[0].properties;
        props.insert("stripe_color".into(), props::color_json(color));
        props.insert("stripe_rows".into(), rows.into());
        props.insert("stripe_columns".into(), columns.into());
        props.insert("grid_lines".into(), grid.into());
        settle(harness);
        boxes_and_lines(harness, color)
    };
    // Four rows of four columns.
    let (none, plain) = set(&mut harness, false, false, false);
    assert_eq!(none, 0);
    assert_eq!(set(&mut harness, true, false, false), (2, plain));
    assert_eq!(set(&mut harness, false, true, false), (8, plain));
    // One under each row, and four across the names and each row.
    assert_eq!(set(&mut harness, false, false, true), (0, plain + 4 + 20));
}

/// The book's picture: `book/src/images/widgets/table.png`.
#[test]
#[ignore = "saves a picture; needs a GPU"]
fn record_table_picture() {
    let robot = Robot::start();
    let csv = robot._server.publish::<String>("/Test/offsets");
    csv.set(OFFSETS.into());
    let mut app = app_for(&robot);
    app.tree.shown = false;
    let mut harness = super::clips::drawn_harness(app, egui::vec2(620.0, 420.0), 1.0);
    put_table(&mut harness, "/Test/offsets", "string", (512.0, 256.0));
    harness.state_mut().locked = true;
    settle(&mut harness);
    drawn_soon(&mut harness, "Front left");
    let image = harness.render().expect("drawn");
    let area = harness.state().grid.area.min;
    let (x, y) = (area.x as u32, area.y as u32);
    let image = image::imageops::crop_imm(&image, x, y, 512, 256).to_image();
    super::clips::save_png(&image, "book/src/images/widgets/table.png");
}
