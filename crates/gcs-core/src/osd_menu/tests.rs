use super::*;

const TARGET: (u8, u8) = (1, 1);

fn number(param: &str) -> OsdMenuLine {
    OsdMenuLine {
        param: param.to_owned(),
        kind: OsdMenuKind::Number,
        min: 0.01,
        max: 0.5,
        increment: 0.005,
    }
}

fn shown(request_id: u32, line: Option<&OsdMenuLine>) -> OSD_PARAM_SHOW_CONFIG_REPLY_DATA {
    OSD_PARAM_SHOW_CONFIG_REPLY_DATA {
        request_id,
        min_value: line.map_or(0.0, |l| l.min as f32),
        max_value: line.map_or(0.0, |l| l.max as f32),
        increment: line.map_or(0.0, |l| l.increment as f32),
        result: if line.is_some() {
            OsdParamConfigError::OSD_PARAM_SUCCESS
        } else {
            OsdParamConfigError::OSD_PARAM_INVALID_PARAMETER_INDEX
        },
        param_id: CharArray::from(line.map_or("", |l| l.param.as_str())),
        config_type: line.map_or(OsdParamConfigType::OSD_PARAM_NONE, |l| to_mav(l.kind)),
    }
}

fn written(request_id: u32, result: OsdParamConfigError) -> OSD_PARAM_CONFIG_REPLY_DATA {
    OSD_PARAM_CONFIG_REPLY_DATA { request_id, result }
}

fn show_request(message: Option<MavMessage>) -> OSD_PARAM_SHOW_CONFIG_DATA {
    match message {
        Some(MavMessage::OSD_PARAM_SHOW_CONFIG(m)) => m,
        other => panic!("expected OSD_PARAM_SHOW_CONFIG, got {other:?}"),
    }
}

fn set(to: OsdMenuLine, now: Instant) -> Result<(MenuRequest, MavMessage), OsdMenuError> {
    MenuRequest::start(
        TARGET,
        5,
        OsdMenuOp::Set {
            line: 3,
            to,
            held: true,
        },
        7,
        now,
    )
}

#[test]
fn reads_nine_lines_one_after_another() {
    let t0 = Instant::now();
    let (mut r, first) = MenuRequest::start(TARGET, 6, OsdMenuOp::Read, 7, t0).unwrap();
    let mut request = show_request(Some(first));
    for line in 1..=MENU_LINES {
        assert_eq!((request.osd_screen, request.osd_index), (6, line));
        // Line 4 holds nothing.
        let held = number(&format!("P{line}"));
        let step = r.on_shown(&shown(request.request_id, (line != 4).then_some(&held)), t0);
        if line < MENU_LINES {
            assert_eq!(step.done, None);
            request = show_request(step.send);
        } else {
            let lines = step.done.unwrap().unwrap();
            assert_eq!(lines.len(), 9);
            assert_eq!(lines[3], None);
            assert_eq!(lines[8], Some(number("P9")));
        }
    }
}

#[test]
fn a_late_reply_to_an_earlier_line_is_ignored() {
    let t0 = Instant::now();
    let (mut r, _) = MenuRequest::start(TARGET, 5, OsdMenuOp::Read, 7, t0).unwrap();
    assert!(r.on_shown(&shown(7, Some(&number("A"))), t0).send.is_some());
    assert_eq!(r.on_shown(&shown(7, Some(&number("A"))), t0), MenuStep::default());
}

fn config(message: Option<MavMessage>) -> OSD_PARAM_CONFIG_DATA {
    match message {
        Some(MavMessage::OSD_PARAM_CONFIG(m)) => m,
        other => panic!("expected OSD_PARAM_CONFIG, got {other:?}"),
    }
}

/// ArduPilot does not save a range equal to the one it uses, so a narrower
/// one goes first and the real one is always a change.
#[test]
fn a_write_sends_a_narrower_range_first_and_must_read_back() {
    let t0 = Instant::now();
    let to = number("ATC_RAT_RLL_P");
    let (mut r, first) = set(to.clone(), t0).unwrap();
    let before = config(Some(first));
    assert_eq!((before.osd_screen, before.osd_index), (5, 3));
    assert_eq!(before.param_id.to_str().unwrap(), "ATC_RAT_RLL_P");
    assert!(before.min_value > 0.01 && before.max_value < 0.5 && before.increment < 0.005);
    assert!(before.min_value < before.max_value && before.increment > 0.0);

    let step = r.on_written(&written(7, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let real = config(step.send);
    assert_eq!(
        (real.request_id, real.min_value, real.max_value, real.increment),
        (8, 0.01, 0.5, 0.005)
    );
    let step = r.on_written(&written(8, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let check = show_request(step.send);
    assert_eq!((check.osd_index, check.request_id), (3, 9));
    assert_eq!(
        r.on_shown(&shown(9, Some(&to)), t0).done,
        Some(Ok(vec![Some(to)]))
    );
}

#[test]
fn a_line_that_reads_back_differently_fails() {
    let t0 = Instant::now();
    let (mut r, _) = set(number("A"), t0).unwrap();
    r.on_written(&written(7, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    r.on_written(&written(8, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let other = OsdMenuLine {
        max: 0.4,
        ..number("A")
    };
    assert_eq!(
        r.on_shown(&shown(9, Some(&other)), t0).done,
        Some(Err(OsdMenuError::NotKept { line: Some(other) }))
    );
}

#[test]
fn a_range_the_vehicle_chooses_is_not_compared() {
    let t0 = Instant::now();
    let to = OsdMenuLine {
        param: "FLTMODE1".to_owned(),
        kind: OsdMenuKind::FlightMode,
        min: 0.0,
        max: 0.0,
        increment: 0.0,
    };
    let (mut r, _) = set(to.clone(), t0).unwrap();
    r.on_written(&written(7, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let read = OsdMenuLine {
        max: 28.0,
        increment: 1.0,
        ..to
    };
    assert_eq!(
        r.on_shown(&shown(8, Some(&read)), t0).done,
        Some(Ok(vec![Some(read)]))
    );
}

#[test]
fn refusals_are_told_apart() {
    let t0 = Instant::now();
    let refused = |result| {
        let (mut r, _) = set(number("A"), t0).unwrap();
        r.on_written(&written(7, result), t0).done
    };
    assert_eq!(
        refused(OsdParamConfigError::OSD_PARAM_INVALID_PARAMETER),
        Some(Err(OsdMenuError::UnknownParam))
    );
    assert_eq!(
        refused(OsdParamConfigError::OSD_PARAM_INVALID_SCREEN),
        Some(Err(OsdMenuError::NoSuchScreen))
    );
}

#[test]
fn asks_three_times_then_gives_up() {
    let t0 = Instant::now();
    let (mut r, first) = MenuRequest::start(TARGET, 5, OsdMenuOp::Read, 7, t0).unwrap();
    assert_eq!(r.tick(t0), MenuStep::default());
    let mut now = t0;
    for _ in 1..REQUEST_TRIES {
        now += REPLY_TIMEOUT;
        assert_eq!(r.tick(now).send, Some(first.clone()));
    }
    now += REPLY_TIMEOUT;
    assert_eq!(r.tick(now).done, Some(Err(OsdMenuError::NoReply)));
}

#[test]
fn lines_that_make_no_sense_are_not_sent() {
    let t0 = Instant::now();
    let bad = [
        OsdMenuLine {
            min: 0.5,
            max: 0.5,
            ..number("A")
        },
        OsdMenuLine {
            increment: -0.1,
            ..number("A")
        },
        OsdMenuLine {
            max: f64::NAN,
            ..number("A")
        },
        // No narrower range fits inside.
        OsdMenuLine {
            min: 1.0,
            max: f64::from(1.0_f32.next_up()),
            ..number("A")
        },
        number(""),
        number("A_NAME_THAT_IS_TOO_LONG"),
    ];
    for line in bad {
        assert_eq!(set(line, t0).unwrap_err(), OsdMenuError::Invalid);
    }
    let op = OsdMenuOp::Set {
        line: 10,
        to: number("A"),
        held: true,
    };
    assert_eq!(
        MenuRequest::start(TARGET, 5, op, 7, t0).unwrap_err(),
        OsdMenuError::Invalid
    );
}

/// ArduPilot uses a guessed range but does not save it: after a restart the
/// line would have the range of the parameter it held before.
#[test]
fn a_guessed_range_is_sent_back_to_be_saved() {
    let t0 = Instant::now();
    let to = OsdMenuLine {
        min: 0.0,
        max: 0.0,
        increment: 0.0,
        ..number("ATC_RAT_RLL_P")
    };
    let guess = OsdMenuLine {
        min: 0.0,
        max: 1.0,
        increment: f64::from(0.135_f32 * 0.01),
        ..to.clone()
    };
    let (mut r, _) = set(to.clone(), t0).unwrap();
    r.on_written(&written(7, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let step = r.on_shown(&shown(8, Some(&guess)), t0);
    assert_eq!(step.done, None);
    assert!(config(step.send).max_value < 1.0);
    let step = r.on_written(&written(9, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let m = config(step.send);
    assert_eq!((m.request_id, m.osd_index), (10, 3));
    assert_eq!((m.min_value, m.max_value, m.increment), (0.0, 1.0, 0.135 * 0.01));

    // Now it has to read back like any range of our own.
    r.on_written(&written(10, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let done = r.on_shown(&shown(11, Some(&guess)), t0).done;
    assert!(
        matches!(&done, Some(Ok(lines)) if lines[0].as_ref().is_some_and(|l| l.max == 1.0)),
        "{done:?}"
    );

    // A negative value gets a step below 0.
    let (mut r, _) = set(to, t0).unwrap();
    r.on_written(&written(7, OsdParamConfigError::OSD_PARAM_SUCCESS), t0);
    let useless = OsdMenuLine {
        increment: -0.5,
        ..guess
    };
    assert_eq!(
        r.on_shown(&shown(8, Some(&useless)), t0).done,
        Some(Err(OsdMenuError::NoRange { line: useless }))
    );
}
