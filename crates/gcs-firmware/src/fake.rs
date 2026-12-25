//! A bootloader to test against, written from ArduPilot's
//! `Tools/AP_Bootloader/bl_protocol.cpp` and not from our own state machine:
//! what it refuses there, it refuses here.

use crate::apj::Apj;
use crate::bootloader::{
    BOOT, CHIP_ERASE, EOC, EXTF_ERASE, EXTF_GET_CRC, EXTF_PROG_MULTI, FAILED, GET_CRC, GET_DEVICE, GET_SYNC,
    INSYNC, INVALID, OK, PROG_MULTI,
};
use crate::crc::crc32;

/// Bytes the bootloader keeps back until `BOOT` (`RESERVE_LEAD_WORDS`).
const KEPT_BACK: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    /// Answers INVALID to the question for external flash.
    NoExtQuestion,
    EraseFails,
    /// The flash keeps this byte wrong.
    BadByte(usize),
    /// No more answers once this many bytes were written.
    SilentAfter(usize),
    /// Starts the firmware without saying so.
    SilentBoot,
    /// Answers that it is there, but not what it is.
    SilentDevice,
}

#[derive(Debug, Clone)]
pub(crate) struct FakeBoard {
    pub board_id: u32,
    pub rev: u32,
    pub flash: Vec<u8>,
    pub ext: Vec<u8>,
    pub ext_percents: Vec<u8>,
    pub fault: Option<Fault>,
    /// `CHIP_ERASE` was carried out.
    pub erased: bool,
    pub booted: bool,
    synced: bool,
    asked: u8,
    /// Only an erase sets them to 0; before it no write fits.
    address: usize,
    ext_address: usize,
    first: Vec<u8>,
    input: Vec<u8>,
}

impl FakeBoard {
    pub fn new(board_id: u32, flash_bytes: usize) -> Self {
        Self {
            board_id,
            rev: 5,
            flash: ramp(flash_bytes).iter().map(|b| b ^ 0x5A).collect(),
            ext: Vec::new(),
            ext_percents: vec![0, 0, 50, 100],
            fault: None,
            erased: false,
            booted: false,
            synced: false,
            asked: 0,
            address: flash_bytes,
            ext_address: usize::MAX,
            first: vec![0xFF; KEPT_BACK],
            input: Vec::new(),
        }
    }

    /// Takes bytes from the wire and gives back what the board sends.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.input.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(len) = self.command_len() {
            if self.input.len() < len {
                break;
            }
            let command: Vec<u8> = self.input.drain(..len).collect();
            if self.booted {
                continue;
            }
            out.extend(self.run(&command));
        }
        out
    }

    fn command_len(&self) -> Option<usize> {
        Some(match *self.input.first()? {
            GET_DEVICE => 3,
            PROG_MULTI | EXTF_PROG_MULTI => usize::from(*self.input.get(1)?) + 3,
            EXTF_ERASE | EXTF_GET_CRC => 6,
            GET_SYNC | CHIP_ERASE | GET_CRC | BOOT => 2,
            _ => 1,
        })
    }

    fn unlocked(&self) -> bool {
        // GET_DEVICE for the protocol, the board and the flash size.
        self.synced && self.asked & 0b1011 == 0b1011
    }

    fn run(&mut self, command: &[u8]) -> Vec<u8> {
        let bad = vec![INSYNC, INVALID];
        let good = vec![INSYNC, OK];
        if command.last() != Some(&EOC) {
            return bad;
        }
        if let Some(Fault::SilentAfter(n)) = self.fault
            && self.erased
            && self.address >= n
        {
            return Vec::new();
        }
        let number = |n: u32| [&n.to_le_bytes()[..], &[INSYNC, OK]].concat();
        let locked = !self.unlocked();
        match command[0] {
            GET_SYNC => {
                self.synced = true;
                good
            }
            GET_DEVICE if self.fault == Some(Fault::SilentDevice) => Vec::new(),
            GET_DEVICE => {
                let value = match command[1] {
                    1 => self.rev,
                    2 => self.board_id,
                    3 => 0,
                    4 => self.flash.len() as u32,
                    6 if self.fault != Some(Fault::NoExtQuestion) => self.ext.len() as u32,
                    _ => return bad,
                };
                self.asked |= 1 << (command[1] - 1);
                number(value)
            }
            CHIP_ERASE | EXTF_ERASE | PROG_MULTI | EXTF_PROG_MULTI if locked => bad,
            CHIP_ERASE => {
                self.erased = true;
                self.flash.fill(0xFF);
                self.first.fill(0xFF);
                self.address = 0;
                if self.fault == Some(Fault::EraseFails) {
                    return vec![INSYNC, FAILED];
                }
                good
            }
            PROG_MULTI => {
                let data = &command[2..command.len() - 1];
                if !data.len().is_multiple_of(4) || self.address + data.len() > self.flash.len() {
                    return bad;
                }
                for (i, byte) in data.iter().enumerate() {
                    let at = self.address + i;
                    if at < KEPT_BACK {
                        self.first[at] = *byte;
                    } else if self.fault == Some(Fault::BadByte(at)) {
                        self.flash[at] = !byte;
                    } else {
                        self.flash[at] = *byte;
                    }
                }
                self.address += data.len();
                good
            }
            GET_CRC => {
                let whole = if self.first[..4] == [0xFF; 4] {
                    self.flash.clone()
                } else {
                    [&self.first[..], &self.flash[KEPT_BACK..]].concat()
                };
                number(crc32(0, &whole))
            }
            EXTF_ERASE => {
                let len = u32::from_le_bytes([command[1], command[2], command[3], command[4]]) as usize;
                if len > self.ext.len() {
                    return bad;
                }
                self.ext[..len].fill(0xFF);
                self.ext_address = 0;
                [&good[..], &self.ext_percents, &good].concat()
            }
            EXTF_PROG_MULTI => {
                let data = &command[2..command.len() - 1];
                if !data.len().is_multiple_of(4)
                    || self.ext_address.saturating_add(data.len()) > self.ext.len()
                {
                    return bad;
                }
                self.ext[self.ext_address..self.ext_address + data.len()].copy_from_slice(data);
                self.ext_address += data.len();
                good
            }
            EXTF_GET_CRC => {
                let len = u32::from_le_bytes([command[1], command[2], command[3], command[4]]) as usize;
                number(crc32(0, &self.ext[..len]))
            }
            BOOT => {
                if self.first[..4] != [0xFF; 4] {
                    self.flash[..KEPT_BACK].copy_from_slice(&self.first);
                }
                self.booted = true;
                if self.fault == Some(Fault::SilentBoot) {
                    return Vec::new();
                }
                good
            }
            _ => bad,
        }
    }
}

/// Bytes that differ from their neighbours, so a shift shows.
pub(crate) fn ramp(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + i / 256) as u8).collect()
}

/// A firmware of whole words.
pub(crate) fn firmware(board_id: u32, image: &[u8], ext_image: &[u8]) -> Apj {
    assert!(image.len().is_multiple_of(4) && ext_image.len().is_multiple_of(4));
    Apj {
        board_id,
        board_name: None,
        git_sha: None,
        image: image.to_vec(),
        ext_image: ext_image.to_vec(),
        image_bytes: image.len() as u32,
        ext_image_bytes: ext_image.len() as u32,
    }
}
