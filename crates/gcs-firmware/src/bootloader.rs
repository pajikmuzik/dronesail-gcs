//! The ArduPilot bootloader protocol, as a pure state machine.
//!
//! Checked against ArduPilot master d0846bf, `Tools/AP_Bootloader/
//! bl_protocol.cpp`:
//!
//! * A command is an opcode, its data and `EOC`; the answer is its data (if
//!   any), `INSYNC` and a status. One command is out at a time.
//! * The bootloader takes no erase and no program command before `GET_SYNC`
//!   and `GET_DEVICE` for the protocol, the board and the flash size. After
//!   those it no longer starts the firmware by itself, so a board that was
//!   identified must be told to: [`Machine::restart`].
//! * Up to the erase nothing changes. `BOOT` before it writes nothing.
//! * `CHIP_ERASE` erases the firmware, never the bootloader itself, and
//!   answers when done; it takes 5 to 30 s.
//! * The first 32 bytes are kept back and written only by `BOOT`. A flash
//!   that breaks off leaves no firmware that could start by accident, and the
//!   board stays in its bootloader, ready for another try.
//! * `GET_CRC` covers the whole flash, erased bytes included, with the bytes
//!   kept back counted as written.
//! * `EXTF_ERASE` answers `INSYNC OK`, then sends percent bytes that never
//!   fall, then `INSYNC` and the result.
//!
//! The order of the steps is that of ArduPilot's own `Tools/scripts/
//! uploader.py`: external flash first, then the board's own.

use std::sync::Arc;
use std::time::Duration;

use gcs_types::{BootloaderRefusal, FlashError, FlashStage};
use tokio::time::Instant;

use crate::apj::Apj;
use crate::crc::{crc_of_flash, crc32};

pub(crate) const EOC: u8 = 0x20;
pub(crate) const INSYNC: u8 = 0x12;
pub(crate) const OK: u8 = 0x10;
pub(crate) const FAILED: u8 = 0x11;
pub(crate) const INVALID: u8 = 0x13;
pub(crate) const BAD_SILICON_REV: u8 = 0x14;

pub(crate) const GET_SYNC: u8 = 0x21;
pub(crate) const GET_DEVICE: u8 = 0x22;
pub(crate) const CHIP_ERASE: u8 = 0x23;
pub(crate) const PROG_MULTI: u8 = 0x27;
pub(crate) const GET_CRC: u8 = 0x29;
pub(crate) const BOOT: u8 = 0x30;
pub(crate) const EXTF_ERASE: u8 = 0x34;
pub(crate) const EXTF_PROG_MULTI: u8 = 0x35;
pub(crate) const EXTF_GET_CRC: u8 = 0x37;

/// Arguments of `GET_DEVICE`.
pub(crate) const DEVICE_BL_REV: u8 = 1;
pub(crate) const DEVICE_BOARD_ID: u8 = 2;
pub(crate) const DEVICE_BOARD_REV: u8 = 3;
pub(crate) const DEVICE_FLASH_SIZE: u8 = 4;
pub(crate) const DEVICE_EXT_FLASH_SIZE: u8 = 6;

/// Protocol revisions with `GET_CRC`, without which a flash cannot be
/// checked. ArduPilot's bootloaders speak 5.
const KNOWN_REVS: std::ops::RangeInclusive<u32> = 3..=5;
/// Bytes in one `PROG_MULTI`: a length byte's worth of whole words, as the
/// official uploader sends.
pub(crate) const CHUNK: usize = 252;

/// A question about the board is answered at once.
const ASK_TIMEOUT: Duration = Duration::from_millis(500);
const PROGRAM_TIMEOUT: Duration = Duration::from_secs(5);
/// 2 MB take up to about 20 s, plus reading them back.
const ERASE_TIMEOUT: Duration = Duration::from_secs(60);
/// Between two percent bytes: one sector of an external chip.
const EXT_ERASE_TIMEOUT: Duration = Duration::from_secs(30);
const CRC_TIMEOUT: Duration = Duration::from_secs(20);
/// `BOOT` still writes the bytes kept back.
const BOOT_TIMEOUT: Duration = Duration::from_secs(5);

/// What a bootloader says about its board.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Identity {
    pub bootloader_rev: u32,
    pub board_id: u32,
    pub board_rev: u32,
    pub flash_bytes: u32,
    pub ext_flash_bytes: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    Send(Vec<u8>),
    /// The board is known. The machine now waits for [`Machine::program`] or
    /// [`Machine::restart`].
    Identified(Identity),
    Progress {
        stage: FlashStage,
        percent: Option<u8>,
    },
    /// The flash holds the firmware, checked, and the bootloader starts it.
    /// `false`: it did not confirm the start.
    Started(bool),
    /// Nothing more will be sent.
    Failed(FlashError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Sync,
    Ask(u8),
    /// Identified, nothing to do yet.
    Ready,
    ExtErase {
        acknowledged: bool,
    },
    /// Bytes sent so far, the chunk that waits for its answer included.
    ExtProgram {
        sent: usize,
    },
    ExtCrc,
    Erase,
    Program {
        sent: usize,
    },
    Crc,
    Boot,
    Over,
}

/// One conversation with one bootloader.
#[derive(Debug)]
pub struct Machine {
    step: Step,
    identity: Identity,
    firmware: Option<Arc<Apj>>,
    received: Vec<u8>,
    deadline: Option<Instant>,
    percent: Option<u8>,
    synced: bool,
    erased: bool,
}

/// The status behind `INSYNC`.
fn refusal(status: u8) -> Option<BootloaderRefusal> {
    match status {
        FAILED => Some(BootloaderRefusal::Failed),
        INVALID => Some(BootloaderRefusal::Invalid),
        BAD_SILICON_REV => Some(BootloaderRefusal::BadSilicon),
        _ => None,
    }
}

impl Machine {
    /// Starts by asking whether there is a bootloader, and for which board.
    pub fn identify(now: Instant) -> (Self, Vec<Output>) {
        let mut machine = Self {
            step: Step::Sync,
            identity: Identity::default(),
            firmware: None,
            received: Vec::new(),
            deadline: None,
            percent: None,
            synced: false,
            erased: false,
        };
        let out = machine.command(Step::Sync, now);
        (machine, vec![out])
    }

    /// When [`Self::on_deadline`] is due.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// A bootloader answered. It may wait for ever now, unless it is told to
    /// start the firmware.
    pub fn synced(&self) -> bool {
        self.synced
    }

    /// An erase was sent: the old firmware must be taken as gone.
    pub fn erased(&self) -> bool {
        self.erased
    }

    /// Whether this firmware may go onto this board. Asked again by
    /// [`Self::program`], so nothing gets past it.
    pub fn check(identity: &Identity, firmware: &Apj) -> Result<(), FlashError> {
        if !KNOWN_REVS.contains(&identity.bootloader_rev) {
            return Err(FlashError::UnknownBootloader {
                rev: identity.bootloader_rev,
            });
        }
        if identity.board_id != firmware.board_id {
            return Err(FlashError::WrongBoard {
                board_id: identity.board_id,
                firmware_board_id: firmware.board_id,
            });
        }
        let fits = |image: &[u8], room: u32| {
            let needed = u32::try_from(image.len()).unwrap_or(u32::MAX);
            if needed > room {
                return Err(FlashError::TooLarge {
                    needed_bytes: needed,
                    room_bytes: room,
                });
            }
            Ok(())
        };
        fits(&firmware.image, identity.flash_bytes)?;
        fits(&firmware.ext_image, identity.ext_flash_bytes)
    }

    /// Erases the board and writes the firmware. Only after
    /// [`Output::Identified`].
    pub fn program(&mut self, firmware: Arc<Apj>, now: Instant) -> Vec<Output> {
        if self.step != Step::Ready {
            return Vec::new();
        }
        if let Err(error) = Self::check(&self.identity, &firmware) {
            return vec![self.fail(error)];
        }
        let first = if firmware.ext_image.is_empty() {
            Step::Erase
        } else {
            Step::ExtErase { acknowledged: false }
        };
        self.firmware = Some(firmware);
        self.enter(first, now)
    }

    /// Starts the firmware the board has, changing nothing. Only after
    /// [`Output::Identified`].
    pub fn restart(&mut self, now: Instant) -> Vec<Output> {
        if self.step != Step::Ready {
            return Vec::new();
        }
        self.enter(Step::Boot, now)
    }

    pub fn on_bytes(&mut self, bytes: &[u8], now: Instant) -> Vec<Output> {
        self.received.extend_from_slice(bytes);
        let mut out = Vec::new();
        while !matches!(self.step, Step::Ready | Step::Over) {
            let more = if let Step::ExtErase { acknowledged: true } = self.step {
                self.on_ext_erase_byte(now)
            } else {
                self.on_answer(now)
            };
            match more {
                Some(more) => out.extend(more),
                None => return out,
            }
        }
        // Nothing is expected now.
        self.received.clear();
        out
    }

    /// The answer did not come in time.
    pub fn on_deadline(&mut self, now: Instant) -> Vec<Output> {
        if self.deadline.is_none_or(|at| now < at) {
            return Vec::new();
        }
        if let Some(refusal) = self.received_refusal() {
            return self.on_refusal(refusal, now);
        }
        if self.step == Step::Boot {
            return vec![self.unconfirmed_start()];
        }
        let stage = self.stage();
        vec![self.fail(FlashError::NoReply { stage })]
    }

    fn image(&self) -> &[u8] {
        self.firmware.as_ref().map_or(&[], |f| &f.image)
    }

    fn ext_image(&self) -> &[u8] {
        self.firmware.as_ref().map_or(&[], |f| &f.ext_image)
    }

    pub fn stage(&self) -> FlashStage {
        match self.step {
            Step::Sync | Step::Ask(_) | Step::Ready => FlashStage::Identifying,
            Step::ExtErase { .. } => FlashStage::ErasingExternal,
            Step::ExtProgram { .. } => FlashStage::WritingExternal,
            Step::ExtCrc => FlashStage::VerifyingExternal,
            Step::Erase => FlashStage::Erasing,
            Step::Program { .. } => FlashStage::Writing,
            Step::Crc => FlashStage::Verifying,
            Step::Boot | Step::Over => FlashStage::Restarting,
        }
    }

    /// The start was asked for and not answered. For a board that was not
    /// touched that only means a replug at worst. After an erase `BOOT` is
    /// also what writes the first bytes, so the flash is not proven.
    pub fn unconfirmed_start(&mut self) -> Output {
        if self.erased {
            return self.fail(FlashError::StartUnconfirmed);
        }
        self.stop();
        Output::Started(false)
    }

    fn stop(&mut self) {
        self.step = Step::Over;
        self.deadline = None;
        self.received.clear();
    }

    fn fail(&mut self, error: FlashError) -> Output {
        self.stop();
        Output::Failed(error)
    }

    /// Goes to a step that the page shows as a new stage.
    fn enter(&mut self, step: Step, now: Instant) -> Vec<Output> {
        let command = self.command(step, now);
        self.percent = matches!(
            step,
            Step::ExtErase { .. } | Step::ExtProgram { .. } | Step::Program { .. }
        )
        .then_some(0);
        let progress = Output::Progress {
            stage: self.stage(),
            percent: self.percent,
        };
        vec![progress, command]
    }

    /// Sends the command of a step and waits for its answer.
    fn command(&mut self, step: Step, now: Instant) -> Output {
        let (mut bytes, timeout) = match step {
            Step::Sync => (vec![GET_SYNC], ASK_TIMEOUT),
            Step::Ask(what) => (vec![GET_DEVICE, what], ASK_TIMEOUT),
            Step::ExtErase { .. } => {
                self.erased = true;
                (with_length(EXTF_ERASE, self.ext_image().len()), EXT_ERASE_TIMEOUT)
            }
            Step::ExtProgram { sent } => (
                chunk_command(EXTF_PROG_MULTI, self.ext_image(), sent),
                PROGRAM_TIMEOUT,
            ),
            Step::ExtCrc => (with_length(EXTF_GET_CRC, self.ext_image().len()), CRC_TIMEOUT),
            Step::Erase => {
                self.erased = true;
                (vec![CHIP_ERASE], ERASE_TIMEOUT)
            }
            Step::Program { sent } => (chunk_command(PROG_MULTI, self.image(), sent), PROGRAM_TIMEOUT),
            Step::Crc => (vec![GET_CRC], CRC_TIMEOUT),
            Step::Boot => (vec![BOOT], BOOT_TIMEOUT),
            Step::Ready | Step::Over => (Vec::new(), Duration::ZERO),
        };
        bytes.push(EOC);
        self.step = match step {
            Step::ExtProgram { sent } => Step::ExtProgram {
                sent: chunk_end(self.ext_image(), sent),
            },
            Step::Program { sent } => Step::Program {
                sent: chunk_end(self.image(), sent),
            },
            other => other,
        };
        self.received.clear();
        self.deadline = Some(now + timeout);
        Output::Send(bytes)
    }

    /// Takes one whole answer off the received bytes; `None` until it is there.
    fn on_answer(&mut self, now: Instant) -> Option<Vec<Output>> {
        let data_len = match self.step {
            Step::Ask(_) | Step::Crc | Step::ExtCrc => 4,
            _ => 0,
        };
        // A refusal comes without the data. Where data is due, these two
        // bytes may also be its beginning: `on_deadline` tells.
        if data_len == 0
            && let Some(refusal) = self.received_refusal()
        {
            return Some(self.on_refusal(refusal, now));
        }
        if self.received.len() < data_len + 2 {
            return None;
        }
        let answer: Vec<u8> = self.received.drain(..data_len + 2).collect();
        let (data, end) = answer.split_at(data_len);
        if end != [INSYNC, OK] {
            let stage = self.stage();
            return Some(vec![self.fail(FlashError::BadReply { stage })]);
        }
        let value = data.iter().rev().fold(0, |v, b| (v << 8) | u32::from(*b));
        Some(self.on_ok(value, now))
    }

    fn received_refusal(&self) -> Option<BootloaderRefusal> {
        match self.received[..] {
            [INSYNC, status] => refusal(status),
            _ => None,
        }
    }

    fn on_refusal(&mut self, refusal: BootloaderRefusal, now: Instant) -> Vec<Output> {
        // Bootloaders without external flash support do not know the question.
        if self.step == Step::Ask(DEVICE_EXT_FLASH_SIZE) && refusal == BootloaderRefusal::Invalid {
            return self.on_ok(0, now);
        }
        let stage = self.stage();
        vec![self.fail(FlashError::Refused { stage, refusal })]
    }

    /// The step is done; `value` is the number it answered, if it does.
    fn on_ok(&mut self, value: u32, now: Instant) -> Vec<Output> {
        match self.step {
            Step::Sync => {
                self.synced = true;
                vec![self.command(Step::Ask(DEVICE_BL_REV), now)]
            }
            Step::Ask(what) => {
                let id = &mut self.identity;
                let next = match what {
                    DEVICE_BL_REV => {
                        id.bootloader_rev = value;
                        DEVICE_EXT_FLASH_SIZE
                    }
                    DEVICE_EXT_FLASH_SIZE => {
                        id.ext_flash_bytes = value;
                        DEVICE_BOARD_ID
                    }
                    DEVICE_BOARD_ID => {
                        id.board_id = value;
                        DEVICE_BOARD_REV
                    }
                    DEVICE_BOARD_REV => {
                        id.board_rev = value;
                        DEVICE_FLASH_SIZE
                    }
                    _ => {
                        id.flash_bytes = value;
                        self.step = Step::Ready;
                        self.deadline = None;
                        return vec![Output::Identified(self.identity)];
                    }
                };
                vec![self.command(Step::Ask(next), now)]
            }
            Step::ExtErase { .. } => {
                self.step = Step::ExtErase { acknowledged: true };
                self.deadline = Some(now + EXT_ERASE_TIMEOUT);
                Vec::new()
            }
            Step::ExtProgram { sent } => {
                if sent < self.ext_image().len() {
                    self.next_chunk(Step::ExtProgram { sent }, sent, self.ext_image().len(), now)
                } else {
                    self.enter(Step::ExtCrc, now)
                }
            }
            Step::ExtCrc => {
                if value != crc32(0, self.ext_image()) {
                    return vec![self.bad_checksum()];
                }
                // Boards that run from external flash have no image for
                // their own.
                let next = if self.image().is_empty() {
                    Step::Boot
                } else {
                    Step::Erase
                };
                self.enter(next, now)
            }
            Step::Erase => self.enter(Step::Program { sent: 0 }, now),
            Step::Program { sent } => {
                if sent < self.image().len() {
                    self.next_chunk(Step::Program { sent }, sent, self.image().len(), now)
                } else {
                    self.enter(Step::Crc, now)
                }
            }
            Step::Crc => {
                if value != crc_of_flash(self.image(), self.identity.flash_bytes as usize) {
                    return vec![self.bad_checksum()];
                }
                self.enter(Step::Boot, now)
            }
            Step::Boot => {
                self.stop();
                vec![Output::Started(true)]
            }
            Step::Ready | Step::Over => Vec::new(),
        }
    }

    fn bad_checksum(&mut self) -> Output {
        let stage = self.stage();
        self.fail(FlashError::BadChecksum { stage })
    }

    fn next_chunk(&mut self, step: Step, sent: usize, total: usize, now: Instant) -> Vec<Output> {
        let mut out = Vec::new();
        out.extend(self.new_percent((sent * 100 / total) as u8));
        out.push(self.command(step, now));
        out
    }

    fn new_percent(&mut self, percent: u8) -> Option<Output> {
        let percent = Some(percent.min(100));
        if percent == self.percent {
            return None;
        }
        self.percent = percent;
        Some(Output::Progress {
            stage: self.stage(),
            percent,
        })
    }

    /// While an external chip is erased the board sends percent bytes. 18 %
    /// is the byte `INSYNC`, but percent never fall, so `INSYNC` with a
    /// smaller status behind it is always the end. `INVALID` (19) and
    /// `BAD_SILICON_REV` (20) are larger, but the board refuses only before it
    /// starts to erase (`PROTO_EXTF_ERASE` in ArduPilot's `bl_protocol.cpp`),
    /// so here they are percent.
    fn on_ext_erase_byte(&mut self, now: Instant) -> Option<Vec<Output>> {
        match self.received[..] {
            [] | [INSYNC] => None,
            [INSYNC, OK, ..] => {
                self.received.drain(..2);
                Some(self.enter(Step::ExtProgram { sent: 0 }, now))
            }
            [INSYNC, FAILED, ..] => Some(self.on_refusal(BootloaderRefusal::Failed, now)),
            [percent, ..] => {
                self.received.remove(0);
                self.deadline = Some(now + EXT_ERASE_TIMEOUT);
                Some(self.new_percent(percent).into_iter().collect())
            }
        }
    }
}

fn with_length(opcode: u8, len: usize) -> Vec<u8> {
    let mut bytes = vec![opcode];
    bytes.extend((len as u32).to_le_bytes());
    bytes
}

fn chunk_end(image: &[u8], from: usize) -> usize {
    (from + CHUNK).min(image.len())
}

fn chunk_command(opcode: u8, image: &[u8], from: usize) -> Vec<u8> {
    let chunk = &image[from..chunk_end(image, from)];
    let mut bytes = Vec::with_capacity(chunk.len() + 3);
    bytes.extend([opcode, chunk.len() as u8]);
    bytes.extend_from_slice(chunk);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeBoard, Fault, firmware, ramp};

    /// Lets the machine talk to the board until neither has more to say.
    fn talk(machine: &mut Machine, board: &mut FakeBoard, first: Vec<Output>) -> Vec<Output> {
        talk_in_pieces(machine, board, first, usize::MAX)
    }

    fn talk_in_pieces(
        machine: &mut Machine,
        board: &mut FakeBoard,
        first: Vec<Output>,
        piece: usize,
    ) -> Vec<Output> {
        let mut now = Instant::now();
        let mut said = Vec::new();
        let mut todo = std::collections::VecDeque::from(first);
        loop {
            let Some(next) = todo.pop_front() else {
                // Silence: let the time run out.
                let Some(at) = machine.deadline() else { return said };
                now = at;
                todo.extend(machine.on_deadline(now));
                continue;
            };
            if let Output::Send(bytes) = next {
                for part in board.feed(&bytes).chunks(piece.min(4096)) {
                    todo.extend(machine.on_bytes(part, now));
                }
            } else {
                said.push(next);
            }
        }
    }

    fn identified(board: &mut FakeBoard) -> (Machine, Vec<Output>) {
        let (mut machine, first) = Machine::identify(Instant::now());
        let said = talk(&mut machine, board, first);
        (machine, said)
    }

    fn flash(board: &mut FakeBoard, apj: &Apj) -> (Machine, Vec<Output>) {
        let (mut machine, _) = identified(board);
        let first = machine.program(Arc::new(apj.clone()), Instant::now());
        let said = talk(&mut machine, board, first);
        (machine, said)
    }

    fn stages(said: &[Output]) -> Vec<FlashStage> {
        let mut stages = Vec::new();
        for output in said {
            if let Output::Progress { stage, .. } = output
                && stages.last() != Some(stage)
            {
                stages.push(*stage);
            }
        }
        stages
    }

    #[test]
    fn identifies_the_board() {
        let mut board = FakeBoard::new(1063, 4096);
        let (machine, said) = identified(&mut board);
        assert_eq!(
            said,
            [Output::Identified(Identity {
                bootloader_rev: 5,
                board_id: 1063,
                board_rev: 0,
                flash_bytes: 4096,
                ext_flash_bytes: 0,
            })]
        );
        assert!(!machine.erased() && machine.deadline().is_none());
        assert!(!board.erased);
    }

    #[test]
    fn a_bootloader_that_does_not_know_external_flash_has_none() {
        let mut board = FakeBoard::new(9, 4096);
        board.fault = Some(Fault::NoExtQuestion);
        let (_, said) = identified(&mut board);
        assert!(matches!(
            said[..],
            [Output::Identified(Identity {
                ext_flash_bytes: 0,
                board_id: 9,
                ..
            })]
        ));
    }

    #[test]
    fn writes_checks_and_starts_the_firmware() {
        // More than one chunk, and not a whole number of them.
        let image = ramp(1000);
        let mut board = FakeBoard::new(1063, 4096);
        let (machine, said) = flash(&mut board, &firmware(1063, &image, &[]));
        assert_eq!(said.last(), Some(&Output::Started(true)));
        assert_eq!(
            stages(&said),
            [
                FlashStage::Erasing,
                FlashStage::Writing,
                FlashStage::Verifying,
                FlashStage::Restarting
            ]
        );
        assert_eq!(&board.flash[..1000], &image[..]);
        assert!(board.flash[1000..].iter().all(|b| *b == 0xFF));
        assert!(board.booted && machine.erased());
        let percents: Vec<_> = said
            .iter()
            .filter_map(|o| match o {
                Output::Progress {
                    stage: FlashStage::Writing,
                    percent,
                } => *percent,
                _ => None,
            })
            .collect();
        assert_eq!(percents, [0, 25, 50, 75]);
    }

    #[test]
    fn answers_may_come_in_pieces() {
        let image = ramp(700);
        let apj = firmware(1063, &image, &ramp(600));
        let mut board = FakeBoard::new(1063, 4096);
        board.ext = vec![0; 4096];
        let (mut machine, first) = Machine::identify(Instant::now());
        talk_in_pieces(&mut machine, &mut board, first, 1);
        let first = machine.program(Arc::new(apj), Instant::now());
        let said = talk_in_pieces(&mut machine, &mut board, first, 1);
        assert_eq!(said.last(), Some(&Output::Started(true)));
        assert_eq!(&board.flash[..700], &image[..]);
    }

    #[test]
    fn a_number_that_looks_like_a_refusal_is_a_number() {
        // Board id bytes 12 11 …: INSYNC FAILED.
        let mut board = FakeBoard::new(0x1112, 4096);
        let (mut machine, first) = Machine::identify(Instant::now());
        let said = talk_in_pieces(&mut machine, &mut board, first, 2);
        assert!(matches!(
            said[..],
            [Output::Identified(Identity { board_id: 0x1112, .. })]
        ));
    }

    #[test]
    fn writes_external_flash_first() {
        let (image, ext) = (ramp(300), ramp(2000));
        let mut board = FakeBoard::new(1189, 4096);
        board.ext = vec![0; 8192];
        let (_, said) = flash(&mut board, &firmware(1189, &image, &ext));
        assert_eq!(said.last(), Some(&Output::Started(true)));
        assert_eq!(
            stages(&said),
            [
                FlashStage::ErasingExternal,
                FlashStage::WritingExternal,
                FlashStage::VerifyingExternal,
                FlashStage::Erasing,
                FlashStage::Writing,
                FlashStage::Verifying,
                FlashStage::Restarting,
            ]
        );
        assert_eq!(&board.ext[..2000], &ext[..]);
        assert_eq!(&board.flash[..300], &image[..]);
    }

    #[test]
    fn a_board_that_runs_from_external_flash_keeps_its_own() {
        let mut board = FakeBoard::new(1189, 4096);
        board.ext = vec![0; 8192];
        let (_, said) = flash(&mut board, &firmware(1189, &[], &ramp(512)));
        assert_eq!(said.last(), Some(&Output::Started(true)));
        assert!(!board.erased);
    }

    #[test]
    fn eighteen_percent_is_not_the_end_of_an_erase() {
        let mut board = FakeBoard::new(1189, 4096);
        board.ext = vec![0; 8192];
        // INSYNC is 18, INVALID 19, BAD_SILICON_REV 20.
        board.ext_percents = vec![0, 16, 17, 18, 18, 19, 20, 90, 100];
        let (_, said) = flash(&mut board, &firmware(1189, &[], &ramp(512)));
        assert_eq!(said.last(), Some(&Output::Started(true)));
    }

    #[test]
    fn never_erases_for_a_firmware_that_does_not_belong() {
        let cases = [
            (
                firmware(140, &ramp(100), &[]),
                FlashError::WrongBoard {
                    board_id: 1063,
                    firmware_board_id: 140,
                },
            ),
            (
                firmware(1063, &ramp(4100), &[]),
                FlashError::TooLarge {
                    needed_bytes: 4100,
                    room_bytes: 4096,
                },
            ),
            (
                firmware(1063, &ramp(100), &ramp(100)),
                FlashError::TooLarge {
                    needed_bytes: 100,
                    room_bytes: 0,
                },
            ),
        ];
        for (apj, error) in cases {
            let mut board = FakeBoard::new(1063, 4096);
            let (machine, said) = flash(&mut board, &apj);
            assert_eq!(said, [Output::Failed(error)]);
            assert!(!board.erased && !machine.erased());
        }
        for rev in [2, 6] {
            let mut board = FakeBoard::new(1063, 4096);
            board.rev = rev;
            let (_, said) = flash(&mut board, &firmware(1063, &ramp(100), &[]));
            assert_eq!(said, [Output::Failed(FlashError::UnknownBootloader { rev })]);
            assert!(!board.erased);
        }
    }

    #[test]
    fn restarts_the_old_firmware_unchanged() {
        let mut board = FakeBoard::new(1063, 4096);
        let before = board.flash.clone();
        let (mut machine, _) = identified(&mut board);
        let first = machine.restart(Instant::now());
        let said = talk(&mut machine, &mut board, first);
        assert_eq!(said.last(), Some(&Output::Started(true)));
        assert!(board.booted && !board.erased && !machine.erased());
        assert_eq!(board.flash, before);
    }

    #[test]
    fn finds_a_byte_the_flash_did_not_take() {
        let mut board = FakeBoard::new(1063, 4096);
        board.fault = Some(Fault::BadByte(400));
        let (machine, said) = flash(&mut board, &firmware(1063, &ramp(1000), &[]));
        assert_eq!(
            said.last(),
            Some(&Output::Failed(FlashError::BadChecksum {
                stage: FlashStage::Verifying
            }))
        );
        // Not started, so nothing half-written can run.
        assert!(!board.booted && machine.erased());
    }

    #[test]
    fn reports_a_refusal_and_silence_with_their_stage() {
        let mut board = FakeBoard::new(1063, 4096);
        board.fault = Some(Fault::EraseFails);
        let (machine, said) = flash(&mut board, &firmware(1063, &ramp(100), &[]));
        assert_eq!(
            said.last(),
            Some(&Output::Failed(FlashError::Refused {
                stage: FlashStage::Erasing,
                refusal: BootloaderRefusal::Failed
            }))
        );
        assert!(machine.erased(), "part of it may be gone");

        let mut board = FakeBoard::new(1063, 4096);
        board.fault = Some(Fault::SilentAfter(504));
        let (_, said) = flash(&mut board, &firmware(1063, &ramp(1000), &[]));
        assert_eq!(
            said.last(),
            Some(&Output::Failed(FlashError::NoReply {
                stage: FlashStage::Writing
            }))
        );
        assert!(!board.booted);
        // Another try on the same board works.
        board.fault = None;
        let (_, said) = flash(&mut board, &firmware(1063, &ramp(1000), &[]));
        assert_eq!(said.last(), Some(&Output::Started(true)));
    }

    #[test]
    fn an_unconfirmed_start_is_said_so() {
        let mut board = FakeBoard::new(1063, 4096);
        board.fault = Some(Fault::SilentBoot);
        let (_, said) = flash(&mut board, &firmware(1063, &ramp(100), &[]));
        assert_eq!(said.last(), Some(&Output::Failed(FlashError::StartUnconfirmed)));
        // Nothing was written: at worst the board needs a replug.
        let mut board = FakeBoard::new(1063, 4096);
        board.fault = Some(Fault::SilentBoot);
        let (mut machine, _) = identified(&mut board);
        let first = machine.restart(Instant::now());
        let said = talk(&mut machine, &mut board, first);
        assert_eq!(said.last(), Some(&Output::Started(false)));
    }

    #[test]
    fn does_nothing_before_the_board_is_known() {
        let now = Instant::now();
        let (mut machine, _) = Machine::identify(now);
        assert!(
            machine
                .program(Arc::new(firmware(1, &ramp(4), &[])), now)
                .is_empty()
        );
        assert!(machine.restart(now).is_empty());
        // Telemetry is not a bootloader's answer.
        let said = machine.on_bytes(&[0xFD, 0x09, 0x00], now);
        assert_eq!(
            said,
            [Output::Failed(FlashError::BadReply {
                stage: FlashStage::Identifying
            })]
        );
    }
}
