//! Links (connections to vehicles), forwarding outputs and their live state.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Identifies a link or output for the lifetime of the app session.
pub type LinkId = u32;

/// How to reach a vehicle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinkConfig {
    /// A serial device: USB to a flight controller, or a telemetry radio
    /// (SiK/RFD900 default 57600 baud, USB CDC usually 115200).
    Serial { port: String, baud: u32 },
    /// Listen for UDP datagrams (e.g. from MAVProxy `--out`, mavlink-router or
    /// an IP radio) and reply to every peer that sent us data.
    UdpListen { bind_host: String, port: u16 },
    /// Send to and receive from one UDP endpoint.
    UdpConnect { host: String, port: u16 },
    /// TCP client, e.g. SITL's SERIAL0 on 127.0.0.1:5760.
    Tcp { host: String, port: u16 },
    /// Play back a `.tlog` file as if it were a live link. Nothing is sent.
    Replay { path: String, speed: f32 },
}

/// Which telemetry rates to request on a link (`SET_MESSAGE_INTERVAL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum StreamProfile {
    /// Rates for normal radios and wired/IP links.
    #[default]
    Normal,
    /// Reduced rates for ELRS/CRSF MAVLink and other slow links.
    LowBandwidth,
}

/// What the UI asks for when it opens a link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LinkRequest {
    pub config: LinkConfig,
    #[serde(default)]
    pub stream_profile: StreamProfile,
    /// Optional user-facing name; otherwise one is derived from the config.
    #[serde(default)]
    pub name: Option<String>,
}

/// Connection state of one link.
///
/// ```text
/// Disconnected → Connecting → AwaitingHeartbeat → Connected ⇄ LinkLost
///                     ↑                                 │
///                     └──────── Reconnecting ←──────────┘ (I/O error)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// Closed by the user (or never opened).
    Disconnected,
    /// Opening the port or socket.
    Connecting,
    /// Open, but no autopilot heartbeat has arrived yet.
    AwaitingHeartbeat,
    /// Autopilot heartbeats arrive within the timeout.
    Connected,
    /// Open, but heartbeats stopped arriving. Recovers on the next heartbeat.
    LinkLost,
    /// The port/socket failed; waiting to open it again.
    Reconnecting,
}

/// Last `RADIO_STATUS` from a SiK/RFD/ELRS radio on this link. Values are the
/// radio's raw units (SiK: roughly `dBm = raw / 1.9 − 127`); 255 ("unknown") is
/// mapped to `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct RadioStatus {
    pub rssi_raw: Option<u8>,
    pub remote_rssi_raw: Option<u8>,
    pub noise_raw: Option<u8>,
    pub remote_noise_raw: Option<u8>,
    /// Packets the radio received with errors (cumulative, as reported).
    pub rx_errors: u32,
    /// Packets the radio's error correction repaired (cumulative).
    pub corrected: u32,
    /// Free space in the radio's transmit buffer, percent.
    pub tx_buffer_pct: Option<u8>,
    /// Milliseconds since this status was received.
    pub age_ms: u32,
}

/// Traffic statistics of one link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LinkStats {
    /// Received bytes per second, averaged over the last few seconds.
    pub rx_bytes_per_s: f64,
    pub tx_bytes_per_s: f64,
    pub rx_frames: f64,
    pub tx_frames: f64,
    /// Frames missing according to MAVLink sequence numbers (cumulative).
    pub lost_frames: f64,
    /// Frames dropped because of a bad checksum (cumulative).
    pub crc_errors: f64,
    /// Share of frames received over the last few seconds, 0–100.
    /// `None` until enough frames have arrived to say.
    pub quality_pct: Option<f32>,
    /// Milliseconds since the last valid frame; `None` if none yet.
    pub last_rx_age_ms: Option<u32>,
    pub radio: Option<RadioStatus>,
}

/// Live view of one link, as shown in the Connect popover.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LinkInfo {
    pub id: LinkId,
    pub name: String,
    pub config: LinkConfig,
    pub stream_profile: StreamProfile,
    pub state: LinkState,
    /// Last open/read error, kept until the link is healthy again.
    pub error: Option<String>,
    /// While `Reconnecting`: milliseconds until the next attempt.
    pub retry_in_ms: Option<u32>,
    pub stats: LinkStats,
    /// System ids of vehicles heard on this link.
    pub vehicle_sysids: Vec<u8>,
}

/// Where traffic is forwarded for other tools (QGC, MAVProxy, a logger).
/// Opt-in and always listed in the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutputConfig {
    /// Send every vehicle frame to `host:port` over UDP and pass replies
    /// (e.g. commands from QGC) back to the vehicles.
    UdpSend { host: String, port: u16 },
}

/// Live view of one forwarding output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct OutputInfo {
    pub id: LinkId,
    pub config: OutputConfig,
    pub open: bool,
    pub error: Option<String>,
    pub tx_frames: f64,
    pub rx_frames: f64,
}

/// What kind of USB device a serial port appears to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SerialPortHint {
    /// A flight controller's own USB port (ArduPilot, CubePilot, Holybro, …).
    FlightController,
    /// A USB-serial chip typical of SiK/RFD900 radios and ELRS modules.
    TelemetryRadio,
}

/// A serial port found on this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct SerialPortInfo {
    /// Path to open, e.g. `/dev/cu.usbmodem1101` or `COM5`.
    pub name: String,
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
    pub hint: Option<SerialPortHint>,
    /// Baud rate that usually fits this device.
    pub suggested_baud: Option<u32>,
}

/// Where the session `.tlog` is being written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct TlogInfo {
    pub path: String,
    pub bytes: f64,
}
