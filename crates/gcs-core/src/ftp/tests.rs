use super::*;

/// A tiny FTP server that answers like ArduPilot's `GCS_FTP` (one session,
/// read only), with a hook to drop replies.
/// Decides whether the vehicle's `n`th reply is lost.
pub(crate) type DropFilter = Box<dyn FnMut(usize, &Packet) -> bool>;

pub(crate) struct FakeVehicle {
    pub(crate) file: Vec<u8>,
    pub(crate) exists: bool,
    open: bool,
    /// Packets per burst before `burst_complete` (ArduPilot: 2000).
    burst_len: usize,
    /// The vehicle refuses the next open with `Fail` (a stale session).
    stale_session: bool,
    last_reply: Option<Packet>,
    sent: usize,
    pub(crate) drop: DropFilter,
}

impl FakeVehicle {
    pub(crate) fn new(file: Vec<u8>) -> Self {
        Self {
            file,
            exists: true,
            open: false,
            burst_len: 2000,
            stale_session: false,
            last_reply: None,
            sent: 0,
            drop: Box::new(|_, _| false),
        }
    }

    fn reply(req: &Packet, seq_add: u16) -> Packet {
        Packet {
            seq: req.seq.wrapping_add(1 + seq_add),
            session: req.session,
            opcode: Opcode::Ack as u8,
            req_opcode: req.opcode,
            burst_complete: false,
            offset: req.offset,
            data: Vec::new(),
        }
    }

    fn nak(req: &Packet, code: u8) -> Packet {
        let mut r = Self::reply(req, 0);
        r.opcode = Opcode::Nak as u8;
        r.data = vec![code];
        r
    }

    /// Replies to one request, after the drop filter.
    pub(crate) fn handle(&mut self, req: &Packet) -> Vec<Packet> {
        let replies = self.answer(req);
        let mut out = Vec::new();
        for r in replies {
            let n = self.sent;
            self.sent += 1;
            if !(self.drop)(n, &r) {
                out.push(r);
            }
        }
        out
    }

    fn answer(&mut self, req: &Packet) -> Vec<Packet> {
        // A retry of the last request gets the last reply again.
        if let Some(last) = &self.last_reply
            && req.seq.wrapping_add(1) == last.seq
            && req.opcode == last.req_opcode
        {
            return vec![last.clone()];
        }
        let replies = match Opcode::from_u8(req.opcode) {
            Some(Opcode::ResetSessions) => {
                self.open = false;
                self.stale_session = false;
                vec![Self::reply(req, 0)]
            }
            Some(Opcode::OpenFileRO) => {
                if self.stale_session || self.open {
                    vec![Self::nak(req, 1)]
                } else if !self.exists {
                    vec![Self::nak(req, 10)]
                } else {
                    self.open = true;
                    let mut r = Self::reply(req, 0);
                    // A virtual file reports an estimate, not its length.
                    r.data = ((self.file.len() as u32) * 2).to_le_bytes().to_vec();
                    vec![r]
                }
            }
            Some(Opcode::BurstReadFile) => {
                let mut out = Vec::new();
                let mut offset = req.offset as usize;
                for i in 0..self.burst_len {
                    if offset >= self.file.len() {
                        let mut eof = Self::nak(req, 6);
                        eof.seq = req.seq.wrapping_add(1 + i as u16);
                        eof.offset = offset as u32;
                        eof.burst_complete = true;
                        out.push(eof);
                        break;
                    }
                    let end = (offset + MAX_DATA).min(self.file.len());
                    let mut r = Self::reply(req, i as u16);
                    r.offset = offset as u32;
                    r.data = self.file[offset..end].to_vec();
                    r.burst_complete = i == self.burst_len - 1;
                    out.push(r);
                    offset = end;
                }
                out
            }
            Some(Opcode::ReadFile) => {
                let offset = req.offset as usize;
                if offset >= self.file.len() {
                    vec![Self::nak(req, 6)]
                } else {
                    let end = (offset + req.data.len()).min(self.file.len());
                    let mut r = Self::reply(req, 0);
                    r.data = self.file[offset..end].to_vec();
                    vec![r]
                }
            }
            Some(Opcode::TerminateSession) => {
                self.open = false;
                vec![Self::reply(req, 0)]
            }
            _ => vec![Self::nak(req, 7)],
        };
        self.last_reply = replies.last().cloned();
        replies
    }
}

fn file(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

/// Runs a read to the end: replies are fed back at once, and the clock
/// moves on by a timeout whenever nothing is in flight.
fn run(vehicle: &mut FakeVehicle) -> (Result<Vec<u8>, FtpError>, usize) {
    run_with(vehicle, |_, _| {})
}

/// Like `run`, with a hook that sees each request before the vehicle does.
fn run_with(
    vehicle: &mut FakeVehicle,
    mut before: impl FnMut(&mut FakeVehicle, &Packet),
) -> (Result<Vec<u8>, FtpError>, usize) {
    let mut now = Instant::now();
    let (mut read, first) = FileRead::start("@PARAM/param.pck", 7, now);
    let mut queue = vec![first];
    let mut requests = 0;
    for _ in 0..10_000 {
        let mut replies = Vec::new();
        for req in queue.drain(..) {
            requests += 1;
            before(vehicle, &req);
            replies.extend(vehicle.handle(&req));
        }
        for r in replies {
            let step = read.on_packet(&r, now);
            if let Some(done) = step.done {
                return (done, requests);
            }
            queue.extend(step.send);
        }
        if queue.is_empty() {
            now += REPLY_TIMEOUT;
            let step = read.tick(now);
            if let Some(done) = step.done {
                return (done, requests);
            }
            queue.extend(step.send);
        }
    }
    panic!("read did not finish");
}

#[test]
fn packet_round_trips() {
    let p = Packet {
        seq: 0xBEEF,
        session: 3,
        opcode: Opcode::Ack as u8,
        req_opcode: Opcode::BurstReadFile as u8,
        burst_complete: true,
        offset: 0x0102_0304,
        data: vec![1, 2, 3],
    };
    let bytes = p.encode();
    assert_eq!(bytes[4], 3, "size byte");
    assert_eq!(Packet::decode(&bytes), p);
}

#[test]
fn reads_a_file_in_one_burst() {
    let data = file(5000);
    let mut v = FakeVehicle::new(data.clone());
    let (result, requests) = run(&mut v);
    assert_eq!(result, Ok(data));
    // open, burst, close
    assert_eq!(requests, 3);
    assert!(!v.open, "session closed");
}

#[test]
fn asks_for_the_next_burst_when_one_completes() {
    let data = file(3000);
    let mut v = FakeVehicle::new(data.clone());
    v.burst_len = 4;
    assert_eq!(run(&mut v).0, Ok(data));
}

#[test]
fn fills_holes_left_by_lost_packets() {
    let data = file(4000);
    let mut v = FakeVehicle::new(data.clone());
    // Lose the 3rd and 7th packets the vehicle sends (burst data).
    v.drop = Box::new(|n, _| n == 3 || n == 7);
    let (result, requests) = run(&mut v);
    assert_eq!(result, Ok(data));
    // open, burst, two ReadFiles, close
    assert_eq!(requests, 5);
}

#[test]
fn fails_when_a_hole_ends_the_file_below_data_already_read() {
    // The first data packet is lost, then the file shrinks before the hole
    // is read: end of file at offset 0, below bytes 239.. we already hold.
    // Zero-filling the hole would hand back a corrupt file.
    let mut v = FakeVehicle::new(file(1000));
    v.drop = Box::new(|n, _| n == 1);
    let (result, _) = run_with(&mut v, |v, req| {
        if req.opcode == Opcode::ReadFile as u8 {
            v.file.clear();
        }
    });
    assert_eq!(
        result,
        Err(FtpError::Nak {
            request: Opcode::ReadFile,
            code: NakCode::EndOfFile
        })
    );
}

#[test]
fn restarts_a_burst_that_stalled() {
    let data = file(4000);
    let mut v = FakeVehicle::new(data.clone());
    // The first burst stops after 5 packets and its EOF never arrives.
    v.drop = Box::new(|n, p| p.req_opcode == Opcode::BurstReadFile as u8 && (6..20).contains(&n));
    assert_eq!(run(&mut v).0, Ok(data));
}

#[test]
fn resets_a_stale_session_once() {
    let data = file(600);
    let mut v = FakeVehicle::new(data.clone());
    v.stale_session = true;
    assert_eq!(run(&mut v).0, Ok(data));
}

#[test]
fn reports_a_missing_file() {
    let mut v = FakeVehicle::new(Vec::new());
    v.exists = false;
    assert_eq!(
        run(&mut v).0,
        Err(FtpError::Nak {
            request: Opcode::OpenFileRO,
            code: NakCode::FileNotFound
        })
    );
}

#[test]
fn gives_up_quickly_when_nothing_answers() {
    let mut v = FakeVehicle::new(file(10));
    v.drop = Box::new(|_, _| true);
    let (result, requests) = run(&mut v);
    assert_eq!(
        result,
        Err(FtpError::TimedOut {
            stage: ReadStage::Opening
        })
    );
    assert_eq!(requests, 1 + usize::from(OPEN_RETRIES));
}

#[test]
fn a_lost_close_still_returns_the_file() {
    let data = file(100);
    let mut v = FakeVehicle::new(data.clone());
    v.drop = Box::new(|_, p| p.req_opcode == Opcode::TerminateSession as u8);
    assert_eq!(run(&mut v).0, Ok(data));
}

#[test]
fn an_empty_file_reads_as_empty() {
    let mut v = FakeVehicle::new(Vec::new());
    assert_eq!(run(&mut v).0, Ok(Vec::new()));
}

#[test]
fn ignores_other_sessions_and_stale_replies() {
    let now = Instant::now();
    let (mut read, open) = FileRead::start("x", 1, now);
    let mut other = FakeVehicle::reply(&open, 0);
    other.session = 2;
    assert_eq!(read.on_packet(&other, now), Step::default());
    let mut stale = FakeVehicle::reply(&open, 0);
    stale.seq = open.seq.wrapping_add(5);
    assert_eq!(read.on_packet(&stale, now), Step::default());
    assert_eq!(read.stage(), ReadStage::Opening);
}

#[test]
fn new_requests_never_look_like_retries() {
    let now = Instant::now();
    let (mut read, open) = FileRead::start("x", 1, now);
    let mut ack = FakeVehicle::reply(&open, 0);
    ack.data = 100u32.to_le_bytes().to_vec();
    let step = read.on_packet(&ack, now);
    let burst = &step.send[0];
    assert_eq!(burst.seq, open.seq.wrapping_add(SEQ_STEP));
    const { assert!(SEQ_STEP > 2001, "past any burst reply sequence") };
}
