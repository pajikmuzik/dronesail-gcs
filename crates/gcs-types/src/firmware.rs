//! ArduPilot firmware: what is published, the file chosen, and a flash
//! through the board's bootloader (ADR 0017).

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::action::CommandRejection;

/// Vehicle types ArduPilot publishes firmware for. Helicopter is Copter's
/// second build; the two keep each other's parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareVehicle {
    Copter,
    Helicopter,
    Plane,
    Rover,
    Sub,
    AntennaTracker,
    Blimp,
}

/// How finished a release is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareChannel {
    /// The current stable release (`OFFICIAL` in ArduPilot's list).
    Stable,
    Beta,
    /// Built every day from ArduPilot's master branch.
    Dev,
    /// A stable release that a newer one replaced.
    OlderStable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct UsbId {
    pub vid: u16,
    pub pid: u16,
}

/// A board ArduPilot publishes firmware for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FirmwareBoard {
    /// ArduPilot's name of the build, e.g. `CubeOrangePlus`. Several builds
    /// (`-bdshot`, …) can share a board id.
    pub platform: String,
    /// The number the board's bootloader reports.
    pub board_id: u32,
    pub brand: Option<String>,
    pub manufacturer: Option<String>,
    /// Shared by many boards: 0x1209:0x5741 alone stands for about 150.
    pub usb_ids: Vec<UsbId>,
    /// USB product names of its bootloader, e.g. `CubeOrangePlus-BL`.
    pub bootloader_names: Vec<String>,
    pub vehicles: Vec<FirmwareVehicle>,
}

/// ArduPilot's firmware list, as last downloaded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FirmwareList {
    pub fetched_unix_s: f64,
    pub boards: Vec<FirmwareBoard>,
}

/// One firmware file ArduPilot publishes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FirmwareRelease {
    /// Its path on ArduPilot's server; names the release in a download.
    pub path: String,
    pub platform: String,
    pub board_id: u32,
    pub vehicle: FirmwareVehicle,
    pub channel: FirmwareChannel,
    /// e.g. `4.7.3`, `4.7.4-beta1`, `4.8.0-dev`.
    pub version: String,
    /// First 8 characters of the commit it was built from.
    pub git_sha: String,
    /// Size of the image for the board's own flash. 0 on boards that run
    /// from an external flash chip.
    pub image_bytes: u32,
}

/// The firmware file ready to be flashed: read, unpacked and checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FirmwareFile {
    /// Names this file in a [`FlashRequest`], so that what the pilot
    /// confirmed is what is written.
    pub id: u32,
    pub file_name: String,
    pub board_id: u32,
    /// The board's name inside the file, when there is one.
    pub board_name: Option<String>,
    pub git_sha: Option<String>,
    pub image_bytes: u32,
    pub ext_image_bytes: u32,
    /// The release it was downloaded as; `None` for a file of the pilot's.
    pub release: Option<FirmwareRelease>,
}

/// What is wrong with an `.apj` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApjProblem {
    /// Not an `.apj` file at all.
    NotApj,
    /// A field is missing or has the wrong type.
    Field { name: String },
    /// The image does not unpack: the file is damaged.
    Damaged,
    /// The image is not as long as the file says.
    Size,
    /// No image inside.
    Empty,
}

/// In what a download differs from ArduPilot's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareMismatch {
    BoardId,
    Size,
    Version,
}

/// Why the list or a firmware file could not be had.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FirmwareError {
    Network {
        message: String,
    },
    /// The server has no such file (any more).
    NotPublished,
    TooLarge {
        max_bytes: u32,
    },
    /// The downloaded list cannot be read.
    BadList {
        message: String,
    },
    /// The list was not downloaded yet, or no longer holds the release.
    NotListed,
    BadFile {
        problem: ApjProblem,
    },
    /// The file is sound, but not the one in the list.
    Mismatch {
        what: FirmwareMismatch,
    },
    /// Reading the file on this computer failed.
    File {
        message: String,
    },
    /// A flash is running; the file it writes cannot be changed.
    Flashing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FirmwareListResult {
    /// `list` is `None` when none was downloaded yet.
    Done {
        list: Option<FirmwareList>,
    },
    Failed {
        error: FirmwareError,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FirmwareFileResult {
    Ready { file: FirmwareFile },
    Cancelled,
    Failed { error: FirmwareError },
}

/// What to flash, and where.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct FlashRequest {
    /// [`FirmwareFile::id`] of the file the pilot confirmed.
    pub file_id: u32,
    /// The serial port of the board; `None` waits for a board to be plugged in.
    pub port: Option<String>,
    /// Do everything up to the erase, then start the old firmware again.
    pub dry_run: bool,
}

/// Where a flash is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FlashStage {
    /// Asking the vehicle to restart into its bootloader.
    Rebooting,
    /// Looking for a board whose bootloader answers.
    WaitingForBoard,
    /// Asking the bootloader which board it is.
    Identifying,
    ErasingExternal,
    WritingExternal,
    VerifyingExternal,
    Erasing,
    Writing,
    Verifying,
    /// Starting the firmware.
    Restarting,
}

/// What the bootloader said about its board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FlashBoard {
    pub port: String,
    pub board_id: u32,
    pub board_rev: u32,
    pub bootloader_rev: u32,
    /// Room for firmware, without the bootloader's own part.
    pub flash_bytes: u32,
    pub ext_flash_bytes: u32,
}

/// What a bootloader answers instead of OK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BootloaderRefusal {
    /// The operation failed, e.g. the flash did not take a value.
    Failed,
    /// It does not take this command, or not now.
    Invalid,
    /// This revision of the chip cannot be programmed.
    BadSilicon,
}

/// Why a flash did not finish.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FlashError {
    /// No firmware is ready, or not the one the pilot confirmed.
    NoFirmware,
    /// Another flash is running.
    Busy,
    /// The vehicle on this port is armed.
    Armed,
    /// The vehicle did not take the restart command.
    RebootRefused { result: CommandRejection },
    /// The port is a telemetry radio's. A board is flashed over its own USB.
    RadioPort,
    /// No bootloader answered.
    NoBoard,
    /// More than one did: which one to flash is a guess.
    SeveralBoards { count: u32 },
    /// The computer does not say which ports it has.
    NoPortList { message: String },
    /// The port cannot be opened, or failed.
    Port { port: String, message: String },
    /// The firmware is for another board. Never overridden.
    WrongBoard { board_id: u32, firmware_board_id: u32 },
    /// The board's flash is too small for the image.
    TooLarge { needed_bytes: u32, room_bytes: u32 },
    /// A bootloader protocol the GCS does not know.
    UnknownBootloader { rev: u32 },
    /// The bootloader stopped answering.
    NoReply { stage: FlashStage },
    /// It answered something that is not part of the protocol.
    BadReply { stage: FlashStage },
    Refused {
        stage: FlashStage,
        refusal: BootloaderRefusal,
    },
    /// What is in the flash is not what was sent.
    BadChecksum { stage: FlashStage },
    /// The firmware is written and checked, but the bootloader did not confirm
    /// the start. That start writes the first bytes, so the board may still
    /// be without firmware.
    StartUnconfirmed,
    /// The GCS core is not running.
    Core { message: String },
}

/// The flash as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FlashStatus {
    Idle,
    Running {
        dry_run: bool,
        stage: FlashStage,
        /// Part of the stage that is done, 0–100; `None` when the bootloader
        /// does not say (erase, checksum).
        percent: Option<u8>,
        /// The pilot must unplug the board and plug it in again.
        replug: bool,
        board: Option<FlashBoard>,
        /// Nothing was changed yet, so it can still be stopped.
        can_cancel: bool,
    },
    Done {
        dry_run: bool,
        board: FlashBoard,
        /// The bootloader confirmed that it starts the firmware. Always so
        /// after a flash; `false` after a dry run: the board may need a replug.
        restarted: bool,
    },
    Cancelled,
    Failed {
        dry_run: bool,
        error: FlashError,
        board: Option<FlashBoard>,
        /// The old firmware is gone. The board stays in its bootloader and
        /// can be flashed again.
        erased: bool,
    },
}
