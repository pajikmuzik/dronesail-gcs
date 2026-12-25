//! ArduPilot firmware for DroneSail GCS (ADR 0017): the list of published
//! firmware, `.apj` files, and flashing a board through its bootloader.
//!
//! * [`manifest`] reads ArduPilot's firmware list.
//! * [`apj`] unpacks and checks a firmware file.
//! * [`bootloader`] is the bootloader protocol as a pure state machine.
//! * [`flash`] finds the board on the serial ports and drives the machine.
//!
//! Nothing here knows Tauri, and nothing here decides *whether* to flash:
//! the pilot's confirmation is the caller's business.

pub mod apj;
pub mod bootloader;
pub mod crc;
pub mod flash;
pub mod manifest;
mod skip_empty;

#[cfg(test)]
mod fake;
