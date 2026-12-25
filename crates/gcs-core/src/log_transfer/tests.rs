//! A simulated vehicle that answers log requests as ArduPilot does.

use super::*;

const TARGET: (u8, u8) = (1, 1);

fn log(id: u16, size: u32) -> VehicleLog {
    VehicleLog {
        id,
        time_utc_s: Some(1_700_000_000 + u32::from(id)),
        size_bytes: size,
    }
}

fn entry(id: u16, num: u16, last: u16) -> LOG_ENTRY_DATA {
    LOG_ENTRY_DATA {
        time_utc: 1_700_000_000 + u32::from(id),
        size: u32::from(id) * 1000,
        id,
        num_logs: num,
        last_log_num: last,
    }
}

fn data(id: u16, ofs: u32, bytes: &[u8]) -> LOG_DATA_DATA {
    let mut d = [0u8; DATA_LEN as usize];
    d[..bytes.len()].copy_from_slice(bytes);
    LOG_DATA_DATA {
        ofs,
        id,
        count: bytes.len() as u8,
        data: d,
    }
}

fn list_request(message: &MavMessage) -> (u16, u16) {
    match message {
        MavMessage::LOG_REQUEST_LIST(r) => (r.start, r.end),
        other => panic!("not a list request: {other:?}"),
    }
}

fn data_request(message: &MavMessage) -> (u32, u32) {
    match message {
        MavMessage::LOG_REQUEST_DATA(r) => (r.ofs, r.count),
        other => panic!("not a data request: {other:?}"),
    }
}

/// Answers a data request from `file`; packets for which `lost` holds never
/// arrive. Returns what the last packet made the job do.
struct Transfer {
    job: LogJob,
    file: Vec<u8>,
    stored: Vec<u8>,
    now: Instant,
    requests: usize,
}

impl Transfer {
    fn new(file: Vec<u8>, listed: u32) -> (Self, MavMessage) {
        let now = Instant::now();
        let (job, first) = LogJob::start(TARGET, LogOp::Download(log(3, listed)), now).unwrap();
        let stored = vec![0; file.len()];
        let transfer = Self {
            job,
            file,
            stored,
            now,
            requests: 0,
        };
        (transfer, first)
    }

    fn run(mut self, first: MavMessage, mut lost: impl FnMut(u32) -> bool) -> (LogOutcome, Self) {
        let mut request = Some(first);
        loop {
            let step = match request.take() {
                Some(r) => self.answer(&r, &mut lost),
                None => {
                    self.now += Duration::from_millis(100);
                    self.job.tick(self.now)
                }
            };
            if let Some(done) = step.done {
                return (done, self);
            }
            request = step.send.into_iter().next();
        }
    }

    fn answer(&mut self, request: &MavMessage, lost: &mut impl FnMut(u32) -> bool) -> Step {
        self.requests += 1;
        let (mut ofs, count) = data_request(request);
        let stop = ofs + count;
        let len = self.file.len() as u32;
        let mut result = Step::default();
        loop {
            let end = (ofs + DATA_LEN).min(stop).min(len).max(ofs.min(len));
            let bytes = self.file.get(ofs as usize..end as usize).unwrap_or(&[]).to_vec();
            if !lost(ofs) {
                self.now += Duration::from_millis(1);
                let step = self.job.on_data(&data(3, ofs, &bytes), self.now);
                if let Some((at, b)) = &step.write {
                    self.stored[*at as usize..*at as usize + b.len()].copy_from_slice(b);
                }
                if step.done.is_some() || !step.send.is_empty() {
                    result = step; // requests sent earlier are dropped by the vehicle
                }
            }
            ofs = end;
            if (bytes.len() as u32) < DATA_LEN || ofs >= stop {
                return result;
            }
        }
    }
}

fn file(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

#[test]
fn asks_for_small_parts_first() {
    for (len, requests) in [(1, 1), (90, 1), (360, 1), (361, 2), (1000, 2), (1800, 3)] {
        let (t, first) = Transfer::new(file(len), len as u32);
        assert_eq!(data_request(&first), (0, FIRST_WINDOW.min(len as u32)));
        let (done, t) = t.run(first, |_| false);
        assert_eq!(
            done,
            LogOutcome::Downloaded {
                bytes: len as u32,
                shorter: false
            }
        );
        assert_eq!(t.stored, t.file);
        assert_eq!(t.requests, requests);
    }
}

#[test]
fn fills_the_holes_of_lost_packets() {
    let len = 200_000;
    let (t, first) = Transfer::new(file(len), len as u32);
    let mut n = 0u32;
    // Every seventh packet is lost, repeats included, and so is the last one.
    let (done, t) = t.run(first, |_| {
        n += 1;
        n.is_multiple_of(7)
    });
    assert!(matches!(done, LogOutcome::Downloaded { shorter: false, .. }));
    assert_eq!(t.stored, t.file);
}

#[test]
fn a_log_shorter_than_listed_ends_only_after_a_second_look() {
    let (t, first) = Transfer::new(file(500), 1000);
    let (done, t) = t.run(first, |_| false);
    assert_eq!(
        done,
        LogOutcome::Downloaded {
            bytes: 500,
            shorter: true
        }
    );
    assert_eq!(t.stored, t.file);
    // The first part, the end, and the second look.
    assert_eq!(t.requests, 3);
}

#[test]
fn a_read_error_does_not_cut_the_log() {
    let now = Instant::now();
    let (mut job, _) = LogJob::start(TARGET, LogOp::Download(log(3, 270)), now).unwrap();
    job.on_data(&data(3, 0, &[1; 90]), now);
    // The card failed once: a packet with no data in the middle.
    let step = job.on_data(&data(3, 90, &[]), now);
    assert_eq!(data_request(&step.send[0]), (90, 180));
    job.on_data(&data(3, 90, &[2; 90]), now);
    let step = job.on_data(&data(3, 180, &[3; 90]), now);
    assert_eq!(
        step.done,
        Some(LogOutcome::Downloaded {
            bytes: 270,
            shorter: false
        })
    );
}

#[test]
fn a_part_the_vehicle_cannot_read_is_not_the_end() {
    let now = Instant::now();
    let start = || {
        LogJob::start(TARGET, LogOp::Download(log(3, 1000)), now)
            .unwrap()
            .0
    };
    let unreadable = Some(LogOutcome::Failed(LogError::Unreadable));
    // Nothing at all.
    let mut job = start();
    job.on_data(&data(3, 0, &[]), now);
    assert_eq!(job.on_data(&data(3, 0, &[]), now).done, unreadable);
    // A hole, with data behind it.
    let mut job = start();
    job.on_data(&data(3, 0, &[1; 90]), now);
    job.on_data(&data(3, 450, &[1; 90]), now);
    job.on_data(&data(3, 90, &[]), now);
    let step = job.on_data(&data(3, 90, &[]), now);
    assert_eq!(step.done, unreadable);
    assert!(matches!(step.send[0], MavMessage::LOG_REQUEST_END(_)));
}

#[test]
fn packets_of_an_earlier_request_are_not_answered_with_requests() {
    let mut now = Instant::now();
    let mut download = LogDownload::new(TARGET, log(3, 90 * 100), now);
    download.window = None;
    assert_eq!(data_request(&download.request(now)), (0, 9000));
    let mut job = LogJob::Download(download);
    job.on_data(&data(3, 0, &[1; 90]), now);
    // One packet is lost, then the link is silent for a moment.
    for packet in 2..20 {
        job.on_data(&data(3, packet * 90, &[1; 90]), now);
    }
    now += DATA_TIMEOUT;
    let step = job.tick(now);
    assert!(matches!(step.send[0], MavMessage::LOG_REQUEST_END(_)));
    assert_eq!(data_request(&step.send[1]), (90, 90));
    // The vehicle goes on with the first request and drops the new one.
    for packet in 20..99 {
        assert_eq!(job.on_data(&data(3, packet * 90, &[1; 90]), now).send, []);
    }
    // At its end the vehicle listens again.
    let step = job.on_data(&data(3, 99 * 90, &[1; 90]), now);
    assert_eq!(data_request(&step.send[0]), (90, 90));
    let step = job.on_data(&data(3, 90, &[1; 90]), now);
    assert!(matches!(
        step.done,
        Some(LogOutcome::Downloaded { shorter: false, .. })
    ));
}

#[test]
fn gives_up_when_the_vehicle_falls_silent() {
    let now = Instant::now();
    let (mut job, _) = LogJob::start(TARGET, LogOp::Download(log(3, 1000)), now).unwrap();
    job.on_data(&data(3, 0, &[1; 90]), now);
    let mut requests = 0;
    for tenth in 1..1000 {
        let step = job.tick(now + Duration::from_millis(100 * tenth));
        requests += step.send.len();
        if let Some(done) = step.done {
            assert_eq!(
                done,
                LogOutcome::Failed(LogError::TimedOut {
                    done: 90,
                    total: Some(1000)
                })
            );
            assert_eq!(requests, usize::from(DATA_RETRIES));
            return;
        }
    }
    panic!("never gave up");
}

#[test]
fn stops_a_download_left_over_from_before() {
    let now = Instant::now();
    let (mut job, _) = LogJob::start(TARGET, LogOp::Download(log(3, 1000)), now).unwrap();
    let step = job.on_data(&data(7, 9000, &[1; 90]), now);
    assert!(matches!(step.send[0], MavMessage::LOG_REQUEST_END(_)));
    assert_eq!(data_request(&step.send[1]), (0, 360));
    assert_eq!(step.write, None);
    // Packets already on their way do not stop our own transfer.
    assert_eq!(job.on_data(&data(7, 9090, &[1; 90]), now), Step::default());
    // Still coming: the request to stop it was lost.
    let step = job.on_data(&data(7, 9180, &[1; 90]), now + END_AGAIN);
    assert!(matches!(step.send[0], MavMessage::LOG_REQUEST_END(_)));

    let (mut list, _) = LogJob::start(TARGET, LogOp::List, now).unwrap();
    let step = list.on_data(&data(7, 9000, &[1; 90]), now);
    assert!(matches!(step.send[0], MavMessage::LOG_REQUEST_END(_)));
    assert_eq!(list_request(&step.send[1]), (0, LAST_LOG));
    assert_eq!(list.on_text("Log download in progress"), Step::default());
}

#[test]
fn another_ground_station_downloading_is_reported() {
    let now = Instant::now();
    for op in [LogOp::List, LogOp::Download(log(1, 500))] {
        let (mut job, _) = LogJob::start(TARGET, op, now).unwrap();
        assert_eq!(job.on_text("EKF3 active"), Step::default());
        let step = job.on_text("Log download in progress");
        assert_eq!(step.done, Some(LogOutcome::Failed(LogError::VehicleBusy)));
    }
}

#[test]
fn an_empty_log_is_not_asked_for() {
    let err = LogJob::start(TARGET, LogOp::Download(log(1, 0)), Instant::now()).unwrap_err();
    assert_eq!(err, LogError::Empty);
}

#[test]
fn lists_logs_and_asks_again_for_lost_entries() {
    let now = Instant::now();
    let (mut job, first) = LogJob::start(TARGET, LogOp::List, now).unwrap();
    assert_eq!(list_request(&first), (0, LAST_LOG));
    for id in [1, 2, 5] {
        assert_eq!(job.on_entry(&entry(id, 6, 6), now), Step::default());
    }
    // The end of the list arrives with holes: 3 and 4.
    let step = job.on_entry(&entry(6, 6, 6), now);
    assert_eq!(list_request(&step.send[0]), (3, 4));
    assert_eq!(job.progress(now).total, Some(6));
    assert_eq!(job.on_entry(&entry(3, 6, 4), now), Step::default());
    // 4 is lost as well: asked for after the silence.
    assert_eq!(job.tick(now + LIST_TIMEOUT / 2), Step::default());
    let step = job.tick(now + LIST_TIMEOUT);
    assert_eq!(list_request(&step.send[0]), (4, 4));
    let step = job.on_entry(&entry(4, 6, 4), now);
    let Some(LogOutcome::Listed(logs)) = step.done else {
        panic!("{step:?}");
    };
    assert_eq!(logs.iter().map(|l| l.id).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn no_logs_and_no_clock() {
    let now = Instant::now();
    let (mut job, _) = LogJob::start(TARGET, LogOp::List, now).unwrap();
    let none = LOG_ENTRY_DATA::default();
    assert_eq!(job.on_entry(&none, now).done, Some(LogOutcome::Listed(vec![])));

    /// The empty date of a FAT card, as the real drone sent it.
    const FAT_EPOCH_UTC_S: u32 = 315_532_800;
    for (sent, shown) in [
        (0, None),
        (FAT_EPOCH_UTC_S, None),
        (1_700_000_000, Some(1_700_000_000)),
    ] {
        let (mut job, _) = LogJob::start(TARGET, LogOp::List, now).unwrap();
        let mut e = entry(1, 1, 1);
        e.time_utc = sent;
        let Some(LogOutcome::Listed(logs)) = job.on_entry(&e, now).done else {
            panic!("not done");
        };
        assert_eq!(logs[0].time_utc_s, shown);
    }
}

/// A vehicle behind a link with a limited speed, a delay and a small buffer
/// that telemetry shares, in steps of one millisecond. ArduPilot fills the
/// buffer as fast as its serial port allows; what doesn't fit is lost.
struct Radio {
    bytes_per_s: u32,
    /// One way.
    delay_ms: u64,
    buffer: u32,
    /// Speed of the vehicle's serial port.
    port_bytes_per_s: u32,
    telemetry_bytes_per_s: u32,
    logs_disarmed: f32,
    /// Every n-th log packet is lost in the air.
    lose_every: u32,
    /// Time the vehicle needs to open the log for every request.
    open_ms: u64,
}

const ELRS: Radio = Radio {
    bytes_per_s: 1665,
    delay_ms: 50,
    buffer: 1024,
    port_bytes_per_s: 46_000,
    telemetry_bytes_per_s: 440,
    logs_disarmed: 0.0,
    lose_every: u32::MAX,
    open_ms: 0,
};
const USB: Radio = Radio {
    bytes_per_s: 207_000,
    delay_ms: 4,
    buffer: 100_000,
    port_bytes_per_s: 207_000,
    ..ELRS
};

#[derive(Debug)]
struct Flown {
    outcome: LogOutcome,
    seconds: f32,
    requests: Vec<u32>,
    /// Frames that did not fit into the buffer.
    dropped: u32,
    /// Longest time a telemetry frame waited in the buffer.
    telemetry_wait_ms: u64,
    identical: bool,
}

#[derive(Clone)]
enum Frame {
    Log(u32, Vec<u8>),
    Setting,
    Telemetry(u64),
}

fn fly(radio: &Radio, size: usize, prepare: impl FnOnce(&mut LogDownload)) -> Flown {
    use std::collections::VecDeque;
    const LOG_FRAME: u32 = 109;
    const TELEMETRY_FRAME: u32 = 44;
    let start = Instant::now();
    let original = file(size);
    let mut stored = vec![0; size];
    let mut download = LogDownload::new(TARGET, log(3, size as u32), start);
    prepare(&mut download);
    let first = download.request(start);
    let mut job = LogJob::Download(download);
    let mut up = VecDeque::from([(radio.delay_ms, first)]);
    let mut down: VecDeque<(u64, Frame)> = VecDeque::new();
    let mut queue: VecDeque<(u32, Frame)> = VecDeque::new();
    let (mut queued, mut port, mut air, mut telemetry) = (0u32, 0.0f32, 0.0f32, 0.0f32);
    let mut sending: Option<(u32, u32)> = None;
    let mut opened_at = 0;
    let mut sent = 0u32;
    let mut flown = Flown {
        outcome: LogOutcome::Failed(LogError::Cancelled),
        seconds: 0.0,
        requests: vec![],
        dropped: 0,
        telemetry_wait_ms: 0,
        identical: false,
    };
    for ms in 0..3_600_000u64 {
        let now = start + Duration::from_millis(ms);
        let mut push = |queue: &mut VecDeque<_>, queued: &mut u32, bytes: u32, frame| {
            if *queued + bytes > radio.buffer {
                flown.dropped += 1;
            } else {
                *queued += bytes;
                queue.push_back((bytes, frame));
            }
        };
        while up.front().is_some_and(|(at, _)| *at <= ms) {
            match up.pop_front().unwrap().1 {
                // Dropped while a transfer runs, as ArduPilot does.
                MavMessage::LOG_REQUEST_DATA(r) if sending.is_none() => {
                    flown.requests.push(r.count);
                    sending = Some((r.ofs, r.ofs + r.count));
                    opened_at = ms + radio.open_ms;
                }
                MavMessage::LOG_REQUEST_END(_) => sending = None,
                MavMessage::PARAM_REQUEST_READ(_) => push(&mut queue, &mut queued, 37, Frame::Setting),
                _ => {}
            }
        }
        telemetry += radio.telemetry_bytes_per_s as f32 / 1000.0;
        if telemetry >= TELEMETRY_FRAME as f32 {
            telemetry -= TELEMETRY_FRAME as f32;
            push(&mut queue, &mut queued, TELEMETRY_FRAME, Frame::Telemetry(ms));
        }
        port = (port + radio.port_bytes_per_s as f32 / 1000.0).min(500.0);
        while let Some((ofs, stop)) = sending
            && ms >= opened_at
            && port >= LOG_FRAME as f32
        {
            port -= LOG_FRAME as f32;
            let end = (ofs + DATA_LEN).min(stop).min(size as u32);
            sent += 1;
            if !sent.is_multiple_of(radio.lose_every) {
                let bytes = original[ofs as usize..end as usize].to_vec();
                push(&mut queue, &mut queued, LOG_FRAME, Frame::Log(ofs, bytes));
            }
            sending = (end < stop && end - ofs == DATA_LEN).then_some((end, stop));
        }
        air = (air + radio.bytes_per_s as f32 / 1000.0).min(500.0);
        while queue.front().is_some_and(|(bytes, _)| *bytes as f32 <= air) {
            let (bytes, frame) = queue.pop_front().unwrap();
            queued -= bytes;
            air -= bytes as f32;
            if let Frame::Telemetry(at) = frame {
                flown.telemetry_wait_ms = flown.telemetry_wait_ms.max(ms - at);
            }
            down.push_back((ms + radio.delay_ms, frame));
        }
        let mut steps = vec![job.tick(now)];
        while down.front().is_some_and(|(at, _)| *at <= ms) {
            steps.push(match down.pop_front().unwrap().1 {
                Frame::Log(ofs, bytes) => job.on_data(&data(3, ofs, &bytes), now),
                Frame::Setting => job.on_param("LOG_DISARMED", radio.logs_disarmed, now),
                Frame::Telemetry(_) => Step::default(),
            });
        }
        for step in steps {
            if let Some((at, b)) = step.write {
                stored[at as usize..at as usize + b.len()].copy_from_slice(&b);
            }
            up.extend(step.send.into_iter().map(|m| (ms + radio.delay_ms, m)));
            if let Some(outcome) = step.done {
                flown.outcome = outcome;
                flown.seconds = ms as f32 / 1000.0;
                flown.identical = stored == original;
                return flown;
            }
        }
    }
    flown
}

const SIZE: usize = 100_000;

#[test]
fn a_slow_radio_keeps_its_telemetry() {
    for delay_ms in [20, 50, 125] {
        let f = fly(&Radio { delay_ms, ..ELRS }, SIZE, |_| {});
        assert!(f.identical && f.dropped == 0, "{f:?}");
        assert!(f.telemetry_wait_ms < 600, "waited {}", f.telemetry_wait_ms);
        assert!(f.requests.iter().all(|&count| count <= SLOW_WINDOW));
        // At least a third of what the radio carries is log.
        assert!(f.seconds < SIZE as f32 / (1665.0 / 3.0), "{} s", f.seconds);
    }
    // The whole log at once, as before, drowns it: this test can fail.
    let whole = fly(&ELRS, SIZE, |d| d.window = None);
    assert!(whole.dropped > 100, "{}", whole.dropped);
}

#[test]
fn a_slow_radio_that_loses_packets_still_gets_the_log() {
    for lose_every in [7, 50] {
        let f = fly(&Radio { lose_every, ..ELRS }, SIZE, |_| {});
        assert!(f.identical && f.dropped == 0, "{f:?}");
        assert!(f.telemetry_wait_ms < 600);
    }
}

#[test]
fn a_fast_link_is_asked_for_the_rest_at_once() {
    let size = 2_000_000;
    let f = fly(&USB, size, |_| {});
    assert!(f.identical);
    assert!(f.requests.len() <= 5, "{:?}", f.requests);
    let whole = fly(&USB, size, |d| d.window = None);
    assert_eq!(whole.requests.len(), 1);
    assert!(
        f.seconds < whole.seconds * 1.05,
        "{} {}",
        f.seconds,
        whole.seconds
    );
    // A packet lost here and there doesn't make it slow.
    let lossy = fly(
        &Radio {
            lose_every: 500,
            ..USB
        },
        size,
        |_| {},
    );
    assert!(
        lossy.identical && lossy.seconds < whole.seconds * 1.3,
        "{} s",
        lossy.seconds
    );
}

#[test]
fn logging_while_disarmed_needs_a_fast_link() {
    // The vehicle would start a new log between the parts.
    let radio = Radio {
        logs_disarmed: 1.0,
        ..ELRS
    };
    let f = fly(&radio, SIZE, |_| {});
    assert_eq!(f.outcome, LogOutcome::Failed(LogError::LogsWhileDisarmed));
    assert_eq!(f.requests.len(), usize::from(SLOW_ROUNDS));
    let fast = fly(
        &Radio {
            logs_disarmed: 1.0,
            ..USB
        },
        SIZE,
        |_| {},
    );
    assert!(fast.identical);
}

#[test]
fn asks_again_for_a_setting_that_got_lost() {
    let t = Instant::now();
    let mut download = LogDownload::new(TARGET, log(3, 1000), t);
    download.slow_rounds = SLOW_ROUNDS - 1;
    download.request(t);
    let mut job = LogJob::Download(download);
    let mut now = t + Duration::from_millis(100);
    let mut step = Step::default();
    for ofs in [0, 90, 180, 270] {
        now += Duration::from_millis(60);
        step = job.on_data(&data(3, ofs, &[1; 90]), now);
    }
    let asks = |step: &Step| matches!(step.send[..], [MavMessage::PARAM_REQUEST_READ(_)]);
    assert!(asks(&step), "{step:?}");
    now += DATA_TIMEOUT;
    assert!(asks(&job.tick(now)));
    assert_eq!(job.on_param("LOG_BITMASK", 1.0, now), Step::default());
    let step = job.on_param("LOG_DISARMED", 0.0, now);
    assert_eq!(data_request(&step.send[0]), (360, 450));
    assert_eq!(job.on_param("LOG_DISARMED", 0.0, now), Step::default());
}

#[test]
fn stops_a_cancelled_log_again_while_it_still_arrives() {
    let t = Instant::now();
    let mut stop = LogStop::new(3, t);
    let mut asked = 0;
    for tenth in 1..=1000 {
        let now = t + Duration::from_millis(100 * tenth);
        assert!(!stop.on_data(&data(4, 0, &[1; 90]), now));
        asked += u32::from(stop.on_data(&data(3, 0, &[1; 90]), now));
        assert!(tenth != 9 || asked == 0);
        assert!(tenth != 10 || asked == 1);
    }
    assert_eq!(asked, u32::from(DATA_RETRIES));
}

#[test]
fn another_transfer_of_a_stopped_log_is_left_alone() {
    let t = Instant::now();
    let mut stop = LogStop::new(3, t);
    let later = t + STOP_QUIET;
    for s in 0..20 {
        assert!(!stop.on_data(&data(3, 0, &[1; 90]), later + Duration::from_secs(s)));
    }
}

#[test]
fn a_long_way_or_a_slow_card_is_no_slow_link() {
    let far = Radio {
        delay_ms: 125,
        bytes_per_s: 1_000_000,
        ..USB
    };
    let slow_card = Radio { open_ms: 300, ..USB };
    for radio in [far, slow_card] {
        // Refused if the link were taken for a slow one.
        let radio = Radio {
            logs_disarmed: 1.0,
            ..radio
        };
        let f = fly(&radio, 2_000_000, |_| {});
        assert!(f.identical, "{f:?}");
        assert!(f.requests.len() <= 5 && f.seconds < 14.0, "{f:?}");
    }
}

#[test]
fn a_fast_link_gets_the_whole_log_in_one_request() {
    // What came before is asked for again: a vehicle that logs while disarmed
    // may renumber its logs between two requests.
    let f = fly(&USB, SIZE, |_| {});
    assert_eq!(f.requests.last(), Some(&(SIZE as u32)));
}

/// A link that delivers its data in one go every now and then looks fast.
#[test]
fn a_radio_that_delivers_in_bursts_stays_slow() {
    let t = Instant::now();
    let mut download = LogDownload::new(TARGET, log(3, 1_000_000), t);
    let mut now = t;
    let mut largest = 0;
    let mut late_requests = vec![];
    let mut request = download.request(t);
    download.logs_disarmed = Some(false);
    for round in 0..200 {
        let (ofs, count) = data_request(&request);
        largest = largest.max(count);
        if round > 50 {
            late_requests.push(count);
        }
        // 1 kB fits into its buffer, the rest is lost.
        now += Duration::from_millis(100 + u64::from(count.min(810)) * 1000 / 1665);
        let mut step = Step::default();
        for part in 0..count.min(810).div_ceil(DATA_LEN) {
            step = download.on_data(&data(3, ofs + part * DATA_LEN, &[1; 90]), now);
        }
        while step.send.is_empty() {
            now += Duration::from_millis(100);
            step = download.tick(now);
        }
        request = step.send.pop().unwrap();
    }
    assert!(largest <= OPEN_WINDOW, "{largest}");
    assert!(late_requests.iter().all(|&count| count <= SLOW_WINDOW));
}
