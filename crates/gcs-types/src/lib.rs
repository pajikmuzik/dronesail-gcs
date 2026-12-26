//! Shared data types for DroneSail GCS.
//!
//! Everything in this crate crosses the Rust ⇄ TypeScript boundary, so it
//! derives [`specta::Type`] and is exported to `src/bindings/` by the Tauri
//! app. Conventions (see `CLAUDE.md`):
//!
//! * SI units internally, with the unit in the field name (`alt_rel_m`).
//! * Unknown values are `Option::None`, never a sentinel such as `0` or `-1`.
//! * Field names stay `snake_case` on both sides, so units stay visible in TS.
//! * Counters that may exceed 2³² are `f64`: TypeScript numbers cannot hold a
//!   `u64` exactly, and specta refuses to export one.

pub mod action;
pub mod calibration;
pub mod file;
pub mod firmware;
pub mod inspector;
pub mod link;
pub mod log;
pub mod maps;
pub mod mission;
pub mod osd;
pub mod param;
pub mod param_meta;
pub mod quicktune;
pub mod settings;
pub mod sitl;
pub mod snapshot;
pub mod telemetry;
pub mod update;
pub mod vehicle;

pub use action::{ActionRequest, ActionResult, ActionUnavailable, CommandRejection, VehicleAction};
pub use calibration::{
    AccelCalibration, AccelPose, AccelStage, CompassCalResult, CompassCalState, CompassCalStatus,
    CompassCalibration, CompassStage, VehicleCalibration,
};
pub use file::{
    FileChange, FileChangeResult, FileDownloadResult, FileError, FileListResult, FileRemoval, FileTask,
    FileTransfer, VehicleFile,
};
pub use firmware::{
    ApjProblem, BootloaderRefusal, FirmwareBoard, FirmwareChannel, FirmwareError, FirmwareFile,
    FirmwareFileResult, FirmwareList, FirmwareListResult, FirmwareMismatch, FirmwareRelease, FirmwareVehicle,
    FlashBoard, FlashError, FlashRequest, FlashStage, FlashStatus, UsbId,
};
pub use inspector::{
    FieldValue, InspectedDetail, InspectedMessage, InspectedSource, InspectorSnapshot, MessageDirection,
    MessageField, MessageKey,
};
pub use link::{
    LinkConfig, LinkId, LinkInfo, LinkRequest, LinkState, LinkStats, OutputConfig, OutputInfo, RadioStatus,
    SerialPortHint, SerialPortInfo, StreamProfile, TlogInfo,
};
pub use log::{
    LogCsvContent, LogDownloadResult, LogError, LogEvent, LogEventKind, LogField, LogFieldRef, LogFormat,
    LogListResult, LogMessage, LogModeSpan, LogSeries, LogSpan, LogSummary, LogTrackPoint, LogTransfer,
    VehicleLog,
};
pub use maps::{
    MapArea, MapAreaError, MapAreaEstimate, MapBounds, MapDownload, MapEstimateResult, OfflineMaps,
};
pub use mission::{
    MissionError, MissionFrame, MissionItem, MissionRejection, MissionResult, MissionTransfer, MissionType,
    PlanFile, PlanFileError, PlanFileFormat, PlanImport, StoredDifference, TransferStage,
};
pub use osd::{OsdMenuError, OsdMenuKind, OsdMenuLine, OsdMenuOp, OsdMenuResult};
pub use param::{
    InvalidValue, Param, ParamError, ParamFile, ParamFileEntry, ParamImport, ParamList, ParamResult,
    ParamSetResult, ParamSource, ParamStage, ParamTransfer, ParamType,
};
pub use param_meta::{
    MetaError, MetaSource, MetaVehicle, ParamBit, ParamMeta, ParamMetaResult, ParamMetaSet, ParamOption,
};
pub use quicktune::{QuickTuneError, QuickTuneOffer, QuickTuneResult, QuickTuneScript};
pub use settings::{
    CustomTileSource, LinkType, LiveLayout, MapLayer, SavedLink, Settings, SetupConfirmation,
    ThemePreference, UnitSystem,
};
pub use sitl::{SitlExit, SitlInstanceInfo, SitlStartRequest, SitlStatus, SitlVehicle};
pub use snapshot::GcsSnapshot;
pub use telemetry::{
    Attitude, AttitudeSample, Battery, Compass, Ekf, EkfFlags, EkfState, FlightMode, GlobalPosition, Gps,
    GpsFix, GuidedTarget, Home, Imu, MissionProgress, NavController, OpticalFlow, Power, PrearmState,
    Rangefinder, RcInput, SensorHealth, ServoOutputs, Severity, StatusMessage, StreamGroup, SystemHealth,
    Terrain, VehicleTelemetry, Vfr, Vibration, Wind,
};
pub use update::{UpdateBlocker, UpdateError, UpdateState, UpdateStatus, UpdateWay};
pub use vehicle::{GcsWarning, PeripheralInfo, SystemStatus, VehicleClass, VehicleInfo};
