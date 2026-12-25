//! The DroneSail GCS core: links, routing, vehicles and protocol services.
//!
//! Every service is a pure state machine with time passed in (see
//! [`core::Core`]); [`driver`] runs them on tokio and owns all I/O.
//! No Tauri dependency.

pub mod actions;
pub mod calibration;
pub mod commands;
pub mod core;
pub mod dedup;
pub mod disarmed_check;
pub mod driver;
pub mod file_sink;
pub mod file_transfer;
pub mod ftp;
pub mod inspector;
pub mod link_state;
pub mod log_transfer;
pub mod message_fields;
pub mod missions;
pub mod modes;
pub mod motor_hold;
pub mod osd_menu;
pub mod param_meta;
pub mod param_write;
pub mod params;
pub mod plan_files;
pub mod quicktune;
mod ranges;
pub mod stats;
pub mod statustext;
pub mod streams;
pub mod telemetry;
pub mod throttle;
pub mod vehicles;

pub use crate::core::{Core, CoreConfig};
pub use crate::driver::{DriverConfig, DriverError, GcsHandle};
