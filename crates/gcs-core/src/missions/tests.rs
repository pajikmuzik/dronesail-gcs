use super::*;

const TARGET: (u8, u8) = (1, 1);

fn waypoint(lat_deg: f64, lon_deg: f64, alt_m: f32) -> MissionItem {
    MissionItem {
        command: 16,
        frame: MissionFrame::Relative,
        param1: Some(0.0),
        param2: Some(0.0),
        param3: Some(0.0),
        param4: None,
        lat_deg,
        lon_deg,
        alt_m,
        autocontinue: true,
    }
}

fn jump(target: f32, repeat: f32) -> MissionItem {
    MissionItem {
        command: 177, // DO_JUMP
        frame: MissionFrame::Mission,
        param1: Some(target),
        param2: Some(repeat),
        param3: None,
        param4: None,
        lat_deg: 0.0,
        lon_deg: 0.0,
        alt_m: 0.0,
        autocontinue: true,
    }
}

fn mission() -> Vec<MissionItem> {
    vec![
        waypoint(49.0, 16.0, 0.0), // home
        waypoint(49.001, 16.001, 30.0),
        jump(1.0, 2.0),
    ]
}

fn request(seq: u16) -> MavMessage {
    MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
        seq,
        target_system: 255,
        target_component: 190,
        mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
    })
}

fn ack(result: MavMissionResult, mission_type: MavMissionType) -> MavMessage {
    MavMessage::MISSION_ACK(MISSION_ACK_DATA {
        target_system: 255,
        target_component: 190,
        mavtype: result,
        mission_type,
        opaque_id: 0,
    })
}

fn accepted() -> MavMessage {
    ack(
        MavMissionResult::MAV_MISSION_ACCEPTED,
        MavMissionType::MAV_MISSION_TYPE_MISSION,
    )
}

fn count(n: u16) -> MavMessage {
    MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
        count: n,
        target_system: 255,
        target_component: 190,
        mission_type: MavMissionType::MAV_MISSION_TYPE_MISSION,
        opaque_id: 0,
    })
}

/// The item as ArduPilot would return it.
fn stored(item: &MissionItem, seq: u16) -> MavMessage {
    let mut wire = to_wire(item, seq, (255, 190), MissionType::Mission).expect("known command");
    // ArduPilot returns items without a position with frame 0.
    if !has_location(item.command) {
        wire.frame = MavFrame::MAV_FRAME_GLOBAL;
    }
    MavMessage::MISSION_ITEM_INT(wire)
}

fn only(outcome: &Outcome) -> &MavMessage {
    assert_eq!(outcome.send.len(), 1, "one message expected: {outcome:?}");
    &outcome.send[0]
}

fn sent_item(outcome: &Outcome) -> u16 {
    match only(outcome) {
        MavMessage::MISSION_ITEM_INT(m) => m.seq,
        other => panic!("item expected, got {other:?}"),
    }
}

fn requested(outcome: &Outcome) -> u16 {
    match only(outcome) {
        MavMessage::MISSION_REQUEST_INT(m) => m.seq,
        other => panic!("request expected, got {other:?}"),
    }
}

fn is_cancel(m: &MavMessage) -> bool {
    matches!(m, MavMessage::MISSION_ACK(a) if a.mavtype == MavMissionResult::MAV_MISSION_OPERATION_CANCELLED)
}

/// Plays the vehicle's side of a download of `items`.
fn serve_download(t: &mut Transfer, items: &[MissionItem], now: Instant) -> Outcome {
    let mut out = t.on_message(&count(items.len() as u16), now);
    for (seq, item) in items.iter().enumerate() {
        assert_eq!(requested(&out), seq as u16);
        out = t.on_message(&stored(item, seq as u16), now);
    }
    out
}

#[test]
fn uploads_then_verifies_by_reading_back() {
    let t0 = Instant::now();
    let items = mission();
    let (mut t, first) = Transfer::upload(TARGET, MissionType::Mission, items.clone(), t0);
    assert!(matches!(first, MavMessage::MISSION_COUNT(ref c) if c.count == 3 && c.target_system == 1));
    for seq in 0..3 {
        assert_eq!(sent_item(&t.on_message(&request(seq), t0)), seq);
    }
    assert_eq!(t.progress().done, 2);
    let out = t.on_message(&accepted(), t0);
    assert!(matches!(only(&out), MavMessage::MISSION_REQUEST_LIST(_)));
    assert_eq!(t.progress().stage, TransferStage::Verify);
    let out = serve_download(&mut t, &items, t0);
    assert!(
        matches!(out.send[0], MavMessage::MISSION_ACK(ref a) if a.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED)
    );
    match out.done {
        Some(MissionResult::Done {
            items: read,
            differences,
        }) => {
            assert_eq!(read.len(), 3);
            assert_eq!(
                read[2].frame,
                MissionFrame::Mission,
                "frame 0 of a DO item is normalised"
            );
            assert!(differences.is_empty(), "{differences:?}");
        }
        other => panic!("done expected, got {other:?}"),
    }
}

#[test]
fn a_repeated_request_gets_the_item_again() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    assert_eq!(sent_item(&t.on_message(&request(0), t0)), 0);
    assert_eq!(sent_item(&t.on_message(&request(1), t0)), 1);
    assert_eq!(sent_item(&t.on_message(&request(1), t0)), 1, "duplicate request");
    assert_eq!(t.progress().done, 1);
}

#[test]
fn an_out_of_range_request_is_ignored() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    assert!(t.on_message(&request(7), t0).send.is_empty());
}

#[test]
fn a_missing_first_request_repeats_the_count_then_gives_up() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    let mut now = t0;
    for _ in 0..MAX_RETRIES {
        now += RETRY_TIMEOUT;
        assert!(matches!(only(&t.tick(now)), MavMessage::MISSION_COUNT(_)));
    }
    now += RETRY_TIMEOUT;
    let out = t.tick(now);
    assert!(is_cancel(only(&out)), "the vehicle is told");
    assert_eq!(
        out.done,
        Some(MissionResult::Failed {
            error: MissionError::TimedOut { seq: None }
        })
    );
    assert_eq!(t.tick(now + RETRY_TIMEOUT), Outcome::default(), "finished");
}

#[test]
fn a_stalled_upload_waits_for_the_vehicle_then_times_out() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    t.on_message(&request(0), t0);
    t.on_message(&request(1), t0);
    let mut now = t0;
    for _ in 0..MAX_RETRIES {
        now += RETRY_TIMEOUT;
        assert!(
            t.tick(now).send.is_empty(),
            "the vehicle repeats its own requests"
        );
    }
    let out = t.tick(now + RETRY_TIMEOUT);
    assert_eq!(
        out.done,
        Some(MissionResult::Failed {
            error: MissionError::TimedOut { seq: Some(1) }
        })
    );
}

#[test]
fn a_request_resets_the_retry_budget() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    let mut now = t0;
    for _ in 0..MAX_RETRIES {
        now += RETRY_TIMEOUT;
        t.tick(now);
    }
    t.on_message(&request(0), now);
    assert!(t.tick(now + RETRY_TIMEOUT).done.is_none());
}

#[test]
fn a_rejection_ends_the_upload() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    t.on_message(&request(0), t0);
    let out = t.on_message(
        &ack(
            MavMissionResult::MAV_MISSION_INVALID_PARAM3,
            MavMissionType::MAV_MISSION_TYPE_MISSION,
        ),
        t0,
    );
    assert_eq!(
        out.done,
        Some(MissionResult::Failed {
            error: MissionError::Rejected {
                result: MissionRejection::InvalidParam { param: 3 }
            }
        })
    );
}

#[test]
fn messages_about_another_list_are_ignored() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    let fence_nack = ack(
        MavMissionResult::MAV_MISSION_ERROR,
        MavMissionType::MAV_MISSION_TYPE_FENCE,
    );
    assert_eq!(t.on_message(&fence_nack, t0), Outcome::default());
}

#[test]
fn an_empty_list_is_cleared() {
    let t0 = Instant::now();
    let (mut t, first) = Transfer::upload(TARGET, MissionType::Fence, Vec::new(), t0);
    assert!(
        matches!(first, MavMessage::MISSION_CLEAR_ALL(ref c) if c.mission_type == MavMissionType::MAV_MISSION_TYPE_FENCE)
    );
    let out = t.on_message(
        &ack(
            MavMissionResult::MAV_MISSION_ACCEPTED,
            MavMissionType::MAV_MISSION_TYPE_FENCE,
        ),
        t0,
    );
    assert!(matches!(only(&out), MavMessage::MISSION_REQUEST_LIST(_)));
    let fence_count = MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
        count: 0,
        mission_type: MavMissionType::MAV_MISSION_TYPE_FENCE,
        ..Default::default()
    });
    let out = t.on_message(&fence_count, t0);
    assert_eq!(
        out.done,
        Some(MissionResult::Done {
            items: vec![],
            differences: vec![]
        })
    );
}

#[test]
fn a_mission_of_only_home_is_cleared() {
    let home = waypoint(49.0, 16.0, 0.0);
    // The vehicle then holds nothing, or its own home.
    for read in [vec![], vec![waypoint(48.5, 15.5, 200.0)]] {
        let t0 = Instant::now();
        let (mut t, first) = Transfer::upload(TARGET, MissionType::Mission, vec![home.clone()], t0);
        assert!(
            matches!(first, MavMessage::MISSION_CLEAR_ALL(ref c) if c.mission_type == MavMissionType::MAV_MISSION_TYPE_MISSION)
        );
        t.on_message(&accepted(), t0);
        match serve_download(&mut t, &read, t0).done {
            Some(MissionResult::Done { items, differences }) => {
                assert_eq!(items.len(), read.len());
                assert!(differences.is_empty(), "{differences:?}");
            }
            other => panic!("done expected, got {other:?}"),
        }
    }
}

#[test]
fn a_mission_left_after_a_clear_is_an_error() {
    let t0 = Instant::now();
    let home = waypoint(49.0, 16.0, 0.0);
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, vec![home], t0);
    t.on_message(&accepted(), t0);
    assert_eq!(
        serve_download(&mut t, &mission(), t0).done,
        Some(MissionResult::Failed {
            error: MissionError::VerifyCount { uploaded: 1, read: 3 }
        })
    );
}

#[test]
fn a_single_fence_or_rally_item_is_uploaded() {
    let t0 = Instant::now();
    for mission_type in [MissionType::Fence, MissionType::Rally] {
        let (_, first) = Transfer::upload(TARGET, mission_type, vec![waypoint(49.0, 16.0, 0.0)], t0);
        assert!(matches!(first, MavMessage::MISSION_COUNT(ref c) if c.count == 1));
    }
}

// ---- the fence count after an upload ---------------------------------------

fn fence_circle() -> MissionItem {
    MissionItem {
        command: 5004, // NAV_FENCE_CIRCLE_EXCLUSION
        param1: Some(25.0),
        ..waypoint(49.0, 16.0, 0.0)
    }
}

fn fence_count(n: u16) -> MavMessage {
    MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
        count: n,
        mission_type: MavMissionType::MAV_MISSION_TYPE_FENCE,
        ..Default::default()
    })
}

/// A fence upload the vehicle has accepted; the count has been asked for.
fn accepted_fence(now: Instant) -> Transfer {
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Fence, vec![fence_circle()], now);
    let wire = MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
        seq: 0,
        mission_type: MavMissionType::MAV_MISSION_TYPE_FENCE,
        ..Default::default()
    });
    assert_eq!(sent_item(&t.on_message(&wire, now)), 0);
    let out = t.on_message(
        &ack(
            MavMissionResult::MAV_MISSION_ACCEPTED,
            MavMissionType::MAV_MISSION_TYPE_FENCE,
        ),
        now,
    );
    assert!(matches!(only(&out), MavMessage::MISSION_REQUEST_LIST(_)));
    t
}

/// ArduPilot accepts a fence before it has counted its points.
#[test]
fn an_early_fence_count_is_asked_for_again() {
    let t0 = Instant::now();
    let mut t = accepted_fence(t0);
    assert_eq!(t.on_message(&fence_count(0), t0), Outcome::default());
    assert_eq!(t.progress().stage, TransferStage::Verify);
    // A second answer to a repeated request changes nothing.
    assert_eq!(t.on_message(&fence_count(0), t0), Outcome::default());
    let early = t0 + RECOUNT_DELAY - Duration::from_millis(1);
    assert_eq!(t.tick(early), Outcome::default(), "not yet");

    let now = t0 + RECOUNT_DELAY;
    assert!(matches!(only(&t.tick(now)), MavMessage::MISSION_REQUEST_LIST(_)));
    assert_eq!(requested(&t.on_message(&fence_count(1), now)), 0);
    let wire = to_wire(&fence_circle(), 0, (255, 190), MissionType::Fence).expect("known");
    let out = t.on_message(&MavMessage::MISSION_ITEM_INT(wire), now);
    assert!(
        matches!(out.done, Some(MissionResult::Done { ref items, .. }) if items.len() == 1),
        "{out:?}"
    );
}

#[test]
fn a_fence_that_stays_uncounted_is_an_error() {
    let t0 = Instant::now();
    let mut t = accepted_fence(t0);
    let mut now = t0;
    for _ in 0..MAX_RECOUNTS {
        assert_eq!(t.on_message(&fence_count(0), now), Outcome::default());
        now += RECOUNT_DELAY;
        assert!(matches!(only(&t.tick(now)), MavMessage::MISSION_REQUEST_LIST(_)));
    }
    assert_eq!(
        t.on_message(&fence_count(0), now).done,
        Some(MissionResult::Failed {
            error: MissionError::VerifyCount { uploaded: 1, read: 0 }
        })
    );
}

#[test]
fn an_unanswered_recount_is_repeated_then_times_out() {
    let t0 = Instant::now();
    let mut t = accepted_fence(t0);
    t.on_message(&fence_count(0), t0);
    let mut now = t0 + RECOUNT_DELAY;
    t.tick(now);
    for _ in 0..MAX_RETRIES {
        now += RETRY_TIMEOUT;
        assert!(matches!(only(&t.tick(now)), MavMessage::MISSION_REQUEST_LIST(_)));
    }
    assert_eq!(
        t.tick(now + RETRY_TIMEOUT).done,
        Some(MissionResult::Failed {
            error: MissionError::TimedOut { seq: None }
        })
    );
}

#[test]
fn only_an_uploaded_fence_is_counted_again() {
    let t0 = Instant::now();
    // Reading an empty fence is no mismatch.
    let (mut t, _) = Transfer::download(TARGET, MissionType::Fence, t0);
    assert!(t.on_message(&fence_count(0), t0).done.is_some());
    // A mission's count is right at once.
    let (mut t, _) = Transfer::upload(TARGET, MissionType::Mission, mission(), t0);
    t.on_message(&accepted(), t0);
    assert_eq!(
        t.on_message(&count(0), t0).done,
        Some(MissionResult::Failed {
            error: MissionError::VerifyCount { uploaded: 3, read: 0 }
        })
    );
}

#[test]
fn downloads_and_repeats_an_unanswered_request() {
    let t0 = Instant::now();
    let items = mission();
    let (mut t, first) = Transfer::download(TARGET, MissionType::Mission, t0);
    assert!(matches!(first, MavMessage::MISSION_REQUEST_LIST(_)));
    assert_eq!(t.progress().total, None);
    assert_eq!(requested(&t.on_message(&count(3), t0)), 0);
    assert_eq!(t.progress().total, Some(3));
    assert_eq!(requested(&t.on_message(&stored(&items[0], 0), t0)), 1);
    // Item 1 is lost: ask again.
    assert_eq!(requested(&t.tick(t0 + RETRY_TIMEOUT)), 1);
    // A late duplicate of item 0 changes nothing.
    assert!(t.on_message(&stored(&items[0], 0), t0).send.is_empty());
    assert_eq!(requested(&t.on_message(&stored(&items[1], 1), t0)), 2);
    let out = t.on_message(&stored(&items[2], 2), t0);
    match out.done {
        Some(MissionResult::Done { items: read, .. }) => {
            assert_eq!(read.len(), 3);
            assert_eq!(read[1].lat_deg, 49.001);
            assert_eq!(read[1].param4, Some(0.0), "as the vehicle returned it");
        }
        other => panic!("done expected, got {other:?}"),
    }
}

#[test]
fn a_repeated_count_asks_for_the_first_item_again() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::download(TARGET, MissionType::Mission, t0);
    t.on_message(&count(2), t0);
    assert_eq!(requested(&t.on_message(&count(2), t0)), 0);
}

#[test]
fn an_empty_download_is_acknowledged() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::download(TARGET, MissionType::Mission, t0);
    let out = t.on_message(&count(0), t0);
    assert!(matches!(only(&out), MavMessage::MISSION_ACK(_)));
    assert_eq!(
        out.done,
        Some(MissionResult::Done {
            items: vec![],
            differences: vec![]
        })
    );
}

#[test]
fn a_silent_vehicle_ends_the_download() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::download(TARGET, MissionType::Rally, t0);
    let mut now = t0;
    for _ in 0..MAX_RETRIES {
        now += RETRY_TIMEOUT;
        assert!(matches!(only(&t.tick(now)), MavMessage::MISSION_REQUEST_LIST(_)));
    }
    let out = t.tick(now + RETRY_TIMEOUT);
    assert!(is_cancel(only(&out)));
    assert!(matches!(
        out.done,
        Some(MissionResult::Failed {
            error: MissionError::TimedOut { seq: None }
        })
    ));
}

#[test]
fn the_vehicle_can_abort_a_download() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::download(TARGET, MissionType::Mission, t0);
    t.on_message(&count(3), t0);
    let out = t.on_message(
        &ack(
            MavMissionResult::MAV_MISSION_ERROR,
            MavMissionType::MAV_MISSION_TYPE_MISSION,
        ),
        t0,
    );
    assert!(matches!(
        out.done,
        Some(MissionResult::Failed {
            error: MissionError::Rejected {
                result: MissionRejection::Error
            }
        })
    ));
}

#[test]
fn cancelling_tells_the_vehicle() {
    let t0 = Instant::now();
    let (mut t, _) = Transfer::download(TARGET, MissionType::Mission, t0);
    let out = t.cancel();
    assert!(is_cancel(only(&out)));
    assert_eq!(
        out.done,
        Some(MissionResult::Failed {
            error: MissionError::Cancelled
        })
    );
    assert_eq!(t.cancel(), Outcome::default());
}

#[test]
fn verify_ignores_home_and_notes_params_stored_differently() {
    let sent = mission();
    let mut read = sent.clone();
    read[0].lat_deg = 50.0; // the real home
    read[1].param1 = Some(2.0); // e.g. a rounded delay
    read[1].param4 = Some(0.0); // unset comes back as 0
    match verify(&sent, &read, MissionType::Mission) {
        MissionResult::Done { differences, .. } => assert_eq!(
            differences,
            vec![StoredDifference {
                seq: 1,
                param: 1,
                sent: Some(0.0),
                stored: Some(2.0)
            }]
        ),
        other => panic!("done expected, got {other:?}"),
    }
}

#[test]
fn verify_fails_on_a_moved_item_or_another_frame() {
    let sent = mission();
    let mut moved = sent.clone();
    moved[1].lat_deg += 1e-6;
    assert_eq!(
        verify(&sent, &moved, MissionType::Mission),
        MissionResult::Failed {
            error: MissionError::VerifyItem { seq: 1 }
        }
    );
    let mut reframed = sent.clone();
    reframed[1].frame = MissionFrame::Amsl;
    assert!(matches!(
        verify(&sent, &reframed, MissionType::Mission),
        MissionResult::Failed { .. }
    ));
    assert_eq!(
        verify(&sent, &sent[..2], MissionType::Mission),
        MissionResult::Failed {
            error: MissionError::VerifyCount { uploaded: 3, read: 2 }
        }
    );
}

#[test]
fn verify_notes_a_rounded_rally_altitude() {
    let mut point = waypoint(49.0, 16.0, 30.4);
    point.command = 5100;
    let mut read = point.clone();
    read.alt_m = 30.0;
    match verify(&[point], &[read], MissionType::Rally) {
        MissionResult::Done { differences, .. } => {
            assert_eq!(differences.len(), 1);
            assert_eq!(differences[0].param, 7);
        }
        other => panic!("done expected, got {other:?}"),
    }
}

#[test]
fn wire_conversion_keeps_positions_and_plain_numbers_apart() {
    let wp = waypoint(49.123_456_7, -16.765_432_1, 42.5);
    let wire = to_wire(&wp, 4, TARGET, MissionType::Mission).expect("known");
    assert_eq!((wire.x, wire.y), (491_234_567, -167_654_321));
    assert_eq!(wire.frame, MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT);
    let back = MissionItem {
        param4: Some(0.0),
        ..wp
    };
    assert_eq!(from_wire(&wire), back);

    let mut digicam = jump(0.0, 0.0);
    digicam.command = 203; // DO_DIGICAM_CONTROL: param 5 is a plain number
    digicam.lat_deg = 1.0;
    let wire = to_wire(&digicam, 0, TARGET, MissionType::Mission).expect("known");
    assert_eq!(wire.x, 1);
    assert_eq!(from_wire(&wire).lat_deg, 1.0);
}

/// ArduPilot refuses the whole list for a NaN in most params
/// (`AP_Mission::sanity_check_params`), e.g. in RTL's unused param 4.
#[test]
fn unset_params_are_sent_as_zero() {
    let rtl = MissionItem {
        command: 20,
        param1: None,
        param2: None,
        ..jump(0.0, 0.0)
    };
    let wire = to_wire(&rtl, 1, TARGET, MissionType::Mission).expect("known");
    assert_eq!(
        [wire.param1, wire.param2, wire.param3, wire.param4],
        [0.0; 4],
        "no NaN on the wire"
    );
    let set = MissionItem {
        param4: Some(90.0),
        ..rtl
    };
    let wire = to_wire(&set, 1, TARGET, MissionType::Mission).expect("known");
    assert_eq!(wire.param4, 90.0, "a set param is kept");
}

/// Sent as 0, these would be commands of their own: wait until midnight UTC,
/// no servo pulse, relay off, fence off.
#[test]
fn a_param_the_vehicle_acts_on_must_have_a_value() {
    let blank = |command, param: u8| {
        let mut item = MissionItem {
            command,
            param1: Some(1.0),
            param2: Some(1.0),
            param3: Some(1.0),
            param4: Some(1.0),
            ..jump(1.0, 1.0)
        };
        match param {
            1 => item.param1 = None,
            2 => item.param2 = None,
            3 => item.param3 = None,
            _ => item.param4 = None,
        }
        check_items(&[waypoint(49.0, 16.0, 0.0), item], MissionType::Mission)
    };
    for (command, param) in [
        (93, 1),
        (183, 2),
        (181, 2),
        (207, 1),
        (1000, 4),
        (31, 2),
        (19, 4),     // a Plane leaves the loiter differently
        (43_000, 3), // GUIDED_CHANGE_SPEED: no entry, so all four count
    ] {
        assert_eq!(
            blank(command, param),
            Err(MissionError::MissingParam { seq: 1, param }),
            "command {command}"
        );
    }
    // The yaw of these, and everything of RTL, is ignored.
    for (command, param) in [(16, 4), (21, 4), (22, 4), (17, 4), (20, 1), (195, 1), (2000, 4)] {
        assert_eq!(blank(command, param), Ok(()), "command {command}");
    }
}

#[test]
fn a_blank_param_of_home_is_no_error() {
    let home = MissionItem {
        param1: None,
        ..waypoint(49.0, 16.0, 0.0)
    };
    assert_eq!(
        check_items(std::slice::from_ref(&home), MissionType::Mission),
        Ok(())
    );
    assert_eq!(
        check_items(&[home], MissionType::Fence),
        Err(MissionError::MissingParam { seq: 0, param: 1 })
    );
}

#[test]
fn a_mission_being_flown_is_not_cleared() {
    let t0 = Instant::now();
    let refused = |mission_type, wire| {
        let (mut t, _) = Transfer::upload(TARGET, mission_type, Vec::new(), t0);
        t.on_message(&ack(MavMissionResult::MAV_MISSION_ERROR, wire), t0)
            .done
    };
    assert_eq!(
        refused(MissionType::Mission, MavMissionType::MAV_MISSION_TYPE_MISSION),
        Some(MissionResult::Failed {
            error: MissionError::ClearRefused
        })
    );
    assert_eq!(
        refused(MissionType::Fence, MavMissionType::MAV_MISSION_TYPE_FENCE),
        Some(MissionResult::Failed {
            error: MissionError::Rejected {
                result: MissionRejection::Error
            }
        })
    );
}

#[test]
fn unknown_commands_cannot_be_sent() {
    let mut odd = jump(0.0, 0.0);
    odd.command = 65_000;
    assert!(to_wire(&odd, 0, TARGET, MissionType::Mission).is_none());
}
