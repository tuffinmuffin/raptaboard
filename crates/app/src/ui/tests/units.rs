//! Topic units (WPILib 2027's `unit` property): known as the server
//! announces them, set later or changed, for widgets with no unit of their
//! own.

// Tests written by Claude.

use super::*;

/// Wait until the app knows `topic`'s unit is `want`.
fn unit_soon(harness: &mut Harness, topic: &str, want: Option<&str>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let unit = harness
            .state()
            .nt
            .units()
            .and_then(|u| u.get(topic).cloned());
        if unit.as_deref() == want {
            return;
        }
        assert!(Instant::now() < deadline, "{topic}'s unit is {unit:?}");
        settle(harness);
    }
}

#[test]
fn a_topics_unit_comes_with_it_and_follows_changes() {
    let robot = Robot::start();
    let server = &robot._server;
    let mut volts = nt4::Properties::new();
    volts.insert("unit".into(), "V".into());
    let battery = server.publish_generic("/Robot/battery", nt4::NtType::Double, volts);
    battery.set(nt4::Value::Double(12.4)).unwrap();
    // Set after publishing, as RobotPy does.
    let lift = server.publish::<f64>("/Robot/lift");
    lift.set(1.0);
    let mut harness = harness_for(&robot);
    unit_soon(&mut harness, "/Robot/battery", Some("V"));
    unit_soon(&mut harness, "/Robot/lift", None);
    let mut inches = nt4::Properties::new();
    inches.insert("unit".into(), "in".into());
    server.set_properties("/Robot/lift", inches);
    unit_soon(&mut harness, "/Robot/lift", Some("in"));
    // Taken away (a property set to null is removed).
    let mut none = nt4::Properties::new();
    none.insert("unit".into(), serde_json::Value::Null);
    server.set_properties("/Robot/lift", none);
    unit_soon(&mut harness, "/Robot/lift", None);
}
