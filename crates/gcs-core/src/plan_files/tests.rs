use super::*;

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/plans")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ok(text: &str) -> PlanFile {
    parse(text).unwrap_or_else(|e| panic!("parse failed: {e:?}"))
}

#[test]
fn reads_a_mission_planner_mission() {
    let plan = ok(&fixture("mission-planner.waypoints"));
    assert_eq!((plan.fence.clone(), plan.rally.clone()), (None, None));
    let mission = plan.mission.expect("a mission");
    assert_eq!(mission.len(), 7);
    assert_eq!(mission[0].frame, MissionFrame::Amsl, "home");
    assert_eq!(mission[0].alt_m, 584.0);
    assert_eq!(mission[2].command, 16);
    assert_eq!(mission[2].param1, Some(2.0));
    assert_eq!(mission[2].lat_deg, -35.362_362);
    assert_eq!(
        mission[3].frame,
        MissionFrame::Mission,
        "DO_CHANGE_SPEED has no position"
    );
    assert_eq!(mission[3].param3, Some(-1.0));
    assert_eq!(mission[5].command, 177);
}

#[test]
fn reads_a_fence_file_and_drops_its_home_line() {
    let plan = ok(&fixture("fence.waypoints"));
    let fence = plan.fence.expect("a fence");
    assert_eq!(plan.mission, None);
    assert_eq!(fence.len(), 4);
    assert!(fence.iter().all(|i| i.command == 5001 && i.param1 == Some(4.0)));
}

#[test]
fn reads_a_qgc_plan_with_a_survey_and_maps_jump_ids() {
    let plan = ok(&fixture("qgc.plan"));
    let mission = plan.mission.expect("a mission");
    // home, takeoff, 4 survey waypoints, DO_JUMP, RTL
    assert_eq!(mission.len(), 8);
    assert_eq!((mission[0].lat_deg, mission[0].alt_m), (-35.36326, 584.0));
    assert_eq!(mission[1].command, 22);
    assert_eq!(mission[1].param4, None, "null is unset");
    assert_eq!(mission[3].lat_deg, -35.36204);
    let jump = &mission[6];
    assert_eq!(jump.command, 177);
    assert_eq!(
        jump.param1,
        Some(3.0),
        "doJumpId 12 is the second survey point, seq 3"
    );

    let fence = plan.fence.expect("a fence");
    assert_eq!(fence.len(), 5);
    assert_eq!(fence[4].command, 5004, "exclusion circle");
    assert_eq!(fence[4].param1, Some(25.0));
    let rally = plan.rally.expect("rally points");
    assert_eq!(rally.len(), 2);
    assert_eq!(rally[1].alt_m, 30.0);
}

#[test]
fn waypoints_round_trip_losslessly() {
    let original = ok(&fixture("mission-planner.waypoints"))
        .mission
        .expect("a mission");
    let mut items = original.clone();
    items[2].param4 = None; // unset survives as NaN
    items[4].frame = MissionFrame::Terrain;
    items[4].lat_deg = -33.865_143_712_345;
    items[4].alt_m = 41.3;
    let again = ok(&write_waypoints(&items)).mission.expect("a mission");
    assert_eq!(again, items);
}

#[test]
fn plans_round_trip_losslessly() {
    let plan = ok(&fixture("qgc.plan"));
    let mut modified = plan.clone();
    if let Some(m) = modified.mission.as_mut() {
        m[2].alt_m = 40.3;
        m[2].frame = MissionFrame::Amsl;
    }
    let written = write_plan(&modified);
    assert!(written.contains("\"Altitude\": 40.3"), "short decimals");
    assert_eq!(ok(&written), modified);
}

#[test]
fn fence_return_point_and_exclusion_polygons_round_trip() {
    let at = |command, p1: f32, lat, lon, alt, frame| MissionItem {
        command,
        frame,
        param1: Some(p1),
        param2: Some(0.0),
        param3: Some(0.0),
        param4: Some(0.0),
        lat_deg: lat,
        lon_deg: lon,
        alt_m: alt,
        autocontinue: true,
    };
    let fence = vec![
        at(5000, 0.0, 49.0, 16.0, 20.0, MissionFrame::Relative),
        at(5002, 3.0, 49.1, 16.1, 0.0, MissionFrame::Amsl),
        at(5002, 3.0, 49.2, 16.1, 0.0, MissionFrame::Amsl),
        at(5002, 3.0, 49.2, 16.2, 0.0, MissionFrame::Amsl),
        at(5001, 3.0, 48.0, 15.0, 0.0, MissionFrame::Amsl),
        at(5001, 3.0, 48.5, 15.0, 0.0, MissionFrame::Amsl),
        at(5001, 3.0, 48.5, 15.5, 0.0, MissionFrame::Amsl),
    ];
    let plan = PlanFile {
        mission: None,
        fence: Some(fence.clone()),
        rally: None,
    };
    let back = ok(&write_plan(&plan));
    // QGC lists polygons before circles and in file order; ours were already.
    assert_eq!(back.fence, Some(fence.clone()));
    assert_eq!(
        back.mission.map(|m| m.len()),
        Some(1),
        "an empty mission is home only"
    );
    assert_eq!(ok(&write_waypoints(&fence)).fence, Some(fence));
}

#[test]
fn rejects_what_it_cannot_read() {
    assert_eq!(parse("hello"), Err(PlanFileError::UnknownFormat));
    assert_eq!(
        parse("QGC WPL 110\n0\t1\t0\t16\t0\t0\t0\t0\t49\t16\n"),
        Err(PlanFileError::BadLine { line: 2 })
    );
    assert_eq!(
        parse("QGC WPL 110\n0\t1\t1\t16\t0\t0\t0\t0\t49\t16\t0\t1\n"),
        Err(PlanFileError::UnsupportedFrame { frame: 1 })
    );
    let mixed = "QGC WPL 110\n0\t1\t0\t16\t0\t0\t0\t0\t49\t16\t0\t1\n\
                 1\t0\t3\t16\t0\t0\t0\t0\t49\t16\t30\t1\n\
                 2\t0\t0\t5100\t0\t0\t0\t0\t49\t16\t30\t1\n";
    assert_eq!(parse(mixed), Err(PlanFileError::MixedTypes));
    assert!(matches!(parse("{ nope"), Err(PlanFileError::BadJson { .. })));
    assert_eq!(
        parse(r#"{"fileType": "Other"}"#),
        Err(PlanFileError::UnknownFormat)
    );
    let landing = r#"{"fileType": "Plan", "mission": {"plannedHomePosition": [49, 16, 0],
        "items": [{"type": "ComplexItem", "complexItemType": "fwLandingPattern"}]}}"#;
    assert!(
        matches!(parse(landing), Err(PlanFileError::BadJson { message }) if message.contains("fwLandingPattern"))
    );
}

#[test]
fn tolerates_a_byte_order_mark_and_blank_lines() {
    let text = format!("\u{feff}{}\r\n\r\n", fixture("fence.waypoints"));
    assert_eq!(ok(&text).fence.map(|f| f.len()), Some(4));
}
