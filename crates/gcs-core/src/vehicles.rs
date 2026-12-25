//! Vehicles and their components, discovered from heartbeats.
//!
//! A *vehicle* is a system whose heartbeat says `autopilot != MAV_AUTOPILOT_INVALID`
//! (and is not a GCS). Its other components (gimbal, camera, companion
//! computer, …) are *peripherals*: they are listed but never decide the
//! vehicle's type, mode or armed state.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use gcs_proto::dialect::{
    AUTOPILOT_VERSION_DATA, HEARTBEAT_DATA, MavAutopilot, MavModeFlag, MavProtocolCapability, MavState,
    MavType,
};
use gcs_types::{
    LinkId, PeripheralInfo, SystemStatus, VehicleCalibration, VehicleClass, VehicleInfo, VehicleTelemetry,
};

use crate::modes;
use crate::stats::millis;

/// A vehicle heard on a link this recently is listed as "on" that link.
const LINK_SEEN_TIMEOUT: Duration = Duration::from_secs(5);
/// A `SYSTEM_TIME.time_boot_ms` this far below the previous value means the
/// autopilot may have rebooted (and forgotten our stream rates).
const REBOOT_BACKSTEP_MS: u32 = 2_000;
/// A clock that stays behind this long is a reboot, whatever link it came by.
/// Late messages end sooner: the newest ones follow them.
const REBOOT_CONFIRM: Duration = Duration::from_secs(5);
/// After a silence this long the vehicle may have restarted. Heartbeats come
/// once a second, so one or two lost on a weak radio don't count.
const RESTART_SILENCE: Duration = Duration::from_secs(3);
/// No link delivers messages later than this.
const LINK_DELAY_MAX_MS: u32 = 30_000;
/// ArduPilot answers parameter requests before it has corrected some of them:
/// Copter sets `MOT_PWM_MIN`/`MAX` for digital ESCs in its first loops
/// (`AP_MotorsMulticopter::update_throttle_range`) and `EK3_IMU_MASK` when the
/// EKF starts (`NavEKF3::InitialiseFilter`), 8.2 s after boot on an F405.
const STARTUP_MIN: Duration = Duration::from_secs(12);
/// An EKF that still reports itself uninitialised this long after boot is not
/// starting any more; it has a problem, and the parameters matter to fix it.
const STARTUP_MAX: Duration = Duration::from_secs(40);
/// `MAV_TYPE_VTOL_TAILSITTER_DUOROTOR` (19) … `MAV_TYPE_VTOL_RESERVED5` (25).
const VTOL_TYPES: std::ops::RangeInclusive<u32> = 19..=25;

/// Whether a vehicle that booted `uptime` ago is still starting. Unknown
/// uptime (no `SYSTEM_TIME` yet) counts as started: the vehicle may never
/// send it.
pub fn is_starting(uptime: Option<Duration>, ekf_starting: bool) -> bool {
    uptime.is_some_and(|up| up < STARTUP_MIN || (ekf_starting && up < STARTUP_MAX))
}

/// Classifies a vehicle from its `MAV_TYPE` (and, for planes, `Q_ENABLE`).
///
/// A plain QuadPlane reports `MAV_TYPE_FIXED_WING`; only tiltrotors,
/// tailsitters or a non-zero `Q_MAV_TYPE` report a VTOL type
/// (ArduPlane `QuadPlane::get_mav_type`).
pub fn classify(mav_type: u32, q_enable: Option<bool>) -> VehicleClass {
    use MavType as T;
    let is = |t: T| mav_type == t as u32;
    if is(T::MAV_TYPE_FIXED_WING) {
        if q_enable == Some(true) {
            VehicleClass::QuadPlane
        } else {
            VehicleClass::Plane
        }
    } else if VTOL_TYPES.contains(&mav_type) {
        VehicleClass::QuadPlane
    } else if [
        T::MAV_TYPE_QUADROTOR,
        T::MAV_TYPE_COAXIAL,
        T::MAV_TYPE_HELICOPTER,
        T::MAV_TYPE_HEXAROTOR,
        T::MAV_TYPE_OCTOROTOR,
        T::MAV_TYPE_TRICOPTER,
        T::MAV_TYPE_DODECAROTOR,
        T::MAV_TYPE_DECAROTOR,
    ]
    .into_iter()
    .any(is)
    {
        VehicleClass::Copter
    } else if is(T::MAV_TYPE_GROUND_ROVER) {
        VehicleClass::Rover
    } else if is(T::MAV_TYPE_SURFACE_BOAT) {
        VehicleClass::Boat
    } else if is(T::MAV_TYPE_SUBMARINE) {
        VehicleClass::Sub
    } else {
        VehicleClass::Other
    }
}

fn system_status(state: MavState) -> SystemStatus {
    match state {
        MavState::MAV_STATE_UNINIT => SystemStatus::Uninit,
        MavState::MAV_STATE_BOOT => SystemStatus::Boot,
        MavState::MAV_STATE_CALIBRATING => SystemStatus::Calibrating,
        MavState::MAV_STATE_STANDBY => SystemStatus::Standby,
        MavState::MAV_STATE_ACTIVE => SystemStatus::Active,
        MavState::MAV_STATE_CRITICAL => SystemStatus::Critical,
        MavState::MAV_STATE_EMERGENCY => SystemStatus::Emergency,
        MavState::MAV_STATE_POWEROFF => SystemStatus::Poweroff,
        MavState::MAV_STATE_FLIGHT_TERMINATION => SystemStatus::FlightTermination,
    }
}

/// ArduPilot sends `APJ_BOARD_ID << 16` as `AUTOPILOT_VERSION.board_version`,
/// and 0 where a board has none (`GCS_MAVLINK::send_autopilot_version`).
pub fn board_id(board_version: u32) -> Option<u32> {
    Some(board_version >> 16).filter(|id| *id != 0)
}

/// The board's serial number as hex digits. ArduPilot sends it as
/// `AUTOPILOT_VERSION.uid2` and leaves the older `uid` at 0
/// (`GCS_MAVLINK::send_autopilot_version`); `None` when both are empty.
pub fn unique_id(uid: u64, uid2: &[u8]) -> Option<String> {
    if uid2.iter().any(|b| *b != 0) {
        return Some(uid2.iter().map(|b| format!("{b:02x}")).collect());
    }
    (uid != 0).then(|| format!("{uid:016x}"))
}

/// Formats `AUTOPILOT_VERSION.flight_sw_version` (`0xMMmmPPTT`), e.g. "4.6.2"
/// or "4.7.0-beta". Type byte: `FIRMWARE_VERSION_TYPE` (255 = official).
pub fn format_firmware_version(v: u32) -> String {
    let [major, minor, patch, kind] = v.to_be_bytes();
    let suffix = match kind {
        0 => "-dev",
        64 => "-alpha",
        128 => "-beta",
        192 => "-rc",
        _ => "",
    };
    format!("{major}.{minor}.{patch}{suffix}")
}

#[derive(Debug, Clone)]
struct Peripheral {
    mav_type: u32,
    last_heartbeat: Instant,
}

/// Whether a vehicle heard again restarted meanwhile is not known yet.
#[derive(Debug, Clone, Copy, Default)]
struct RestartCheck {
    /// When the first clock after the silence arrived.
    first_clock: Option<Instant>,
}

#[derive(Debug, Clone)]
pub struct Vehicle {
    pub system_id: u8,
    pub component_id: u8,
    pub mav_type: u32,
    pub base_mode: MavModeFlag,
    pub custom_mode: u32,
    pub system_status: SystemStatus,
    pub last_heartbeat: Instant,
    /// Last heartbeat per link.
    pub links: HashMap<LinkId, Instant>,
    pub firmware_version: Option<String>,
    /// ArduPilot's number of the board, see [`board_id`].
    pub board_id: Option<u32>,
    /// The board's serial number, see [`unique_id`].
    pub unique_id: Option<String>,
    /// `AUTOPILOT_VERSION.capabilities` (`MAV_PROTOCOL_CAPABILITY` bits).
    pub capabilities: Option<MavProtocolCapability>,
    /// `Q_ENABLE` parameter; only asked for fixed-wing vehicles.
    pub q_enable: Option<bool>,
    /// The newest `SYSTEM_TIME.time_boot_ms`, and when it arrived.
    last_boot: Option<(u32, Instant)>,
    /// The last `time_boot_ms` heard on each link.
    link_boot_ms: BTreeMap<LinkId, u32>,
    /// Since when every `SYSTEM_TIME` has been behind the newest one.
    behind_since: Option<Instant>,
    /// Time since boot at the given moment.
    uptime: Option<(Duration, Instant)>,
    /// Set after a silence until the clock tells whether the vehicle restarted.
    restart_check: Option<RestartCheck>,
    peripherals: BTreeMap<u8, Peripheral>,
}

impl Vehicle {
    pub fn class(&self) -> VehicleClass {
        classify(self.mav_type, self.q_enable)
    }

    /// Whether the vehicle speaks MAVLink FTP; `None` until
    /// `AUTOPILOT_VERSION` arrived.
    pub fn supports_ftp(&self) -> Option<bool> {
        self.capabilities
            .map(|c| c.contains(MavProtocolCapability::MAV_PROTOCOL_CAPABILITY_FTP))
    }

    pub fn armed(&self) -> bool {
        self.base_mode.contains(MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED)
    }

    pub fn mode_name(&self) -> Option<&'static str> {
        self.base_mode
            .contains(MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED)
            .then(|| modes::mode_name(self.class(), self.custom_mode))?
    }

    /// Links the vehicle was heard on recently, most recent first.
    pub fn live_links(&self, now: Instant) -> Vec<LinkId> {
        let mut links: Vec<_> = self
            .links
            .iter()
            .filter(|(_, t)| now.saturating_duration_since(**t) < LINK_SEEN_TIMEOUT)
            .collect();
        links.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        links.into_iter().map(|(id, _)| *id).collect()
    }

    /// The link to send commands on: the one that heard it most recently.
    /// Commands go out on one link only, so none executes twice.
    pub fn command_link(&self, now: Instant) -> Option<LinkId> {
        self.live_links(now).first().copied()
    }
}

/// No one swaps a flight controller behind a radio faster than this.
const BOARD_SWAP_SILENCE: Duration = Duration::from_secs(5);

/// Something the core must react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryEvent {
    /// First heartbeat from a new vehicle.
    NewVehicle { system_id: u8 },
    /// Heartbeat from a ground station (system id, link).
    GcsHeartbeat { system_id: u8 },
    /// The autopilot was silent for long enough to swap the board.
    HeardAgain { system_id: u8 },
    /// The autopilot rebooted (stream rates are lost).
    Rebooted { system_id: u8 },
}

#[derive(Debug, Default)]
pub struct VehicleRegistry {
    vehicles: BTreeMap<u8, Vehicle>,
    /// Peripherals heard before their vehicle.
    orphans: BTreeMap<(u8, u8), Peripheral>,
}

impl VehicleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, system_id: u8) -> Option<&Vehicle> {
        self.vehicles.get(&system_id)
    }

    pub fn vehicles(&self) -> impl Iterator<Item = &Vehicle> {
        self.vehicles.values()
    }

    /// Handles a heartbeat. Returns `(is_autopilot, event)`: `is_autopilot`
    /// tells the link state machine that this heartbeat keeps the link alive.
    pub fn on_heartbeat(
        &mut self,
        link: LinkId,
        system_id: u8,
        component_id: u8,
        hb: &HEARTBEAT_DATA,
        now: Instant,
    ) -> (bool, Option<RegistryEvent>) {
        let mav_type = hb.mavtype as u32;
        if hb.mavtype == MavType::MAV_TYPE_GCS {
            return (false, Some(RegistryEvent::GcsHeartbeat { system_id }));
        }
        let is_autopilot = hb.autopilot != MavAutopilot::MAV_AUTOPILOT_INVALID;
        match self.vehicles.get_mut(&system_id) {
            Some(v) if v.component_id == component_id => {
                v.mav_type = mav_type;
                v.base_mode = hb.base_mode;
                v.custom_mode = hb.custom_mode;
                v.system_status = system_status(hb.system_status);
                let silence = now.saturating_duration_since(v.last_heartbeat);
                v.last_heartbeat = now;
                v.links.insert(link, now);
                // A vehicle whose clock never came can't be checked this way.
                if silence >= RESTART_SILENCE && v.last_boot.is_some() {
                    v.restart_check = Some(RestartCheck::default());
                }
                let again = silence >= BOARD_SWAP_SILENCE;
                (true, again.then_some(RegistryEvent::HeardAgain { system_id }))
            }
            Some(v) => {
                v.peripherals.insert(
                    component_id,
                    Peripheral {
                        mav_type,
                        last_heartbeat: now,
                    },
                );
                (false, None)
            }
            None if is_autopilot => {
                let orphan_keys: Vec<_> = self
                    .orphans
                    .range((system_id, 0)..=(system_id, u8::MAX))
                    .map(|(k, _)| *k)
                    .collect();
                let peripherals = orphan_keys
                    .into_iter()
                    .filter_map(|key| self.orphans.remove(&key).map(|p| (key.1, p)))
                    .collect();
                self.vehicles.insert(
                    system_id,
                    Vehicle {
                        system_id,
                        component_id,
                        mav_type,
                        base_mode: hb.base_mode,
                        custom_mode: hb.custom_mode,
                        system_status: system_status(hb.system_status),
                        last_heartbeat: now,
                        links: HashMap::from([(link, now)]),
                        firmware_version: None,
                        board_id: None,
                        unique_id: None,
                        capabilities: None,
                        q_enable: None,
                        last_boot: None,
                        link_boot_ms: BTreeMap::new(),
                        behind_since: None,
                        uptime: None,
                        restart_check: None,
                        peripherals,
                    },
                );
                (true, Some(RegistryEvent::NewVehicle { system_id }))
            }
            None => {
                self.orphans.insert(
                    (system_id, component_id),
                    Peripheral {
                        mav_type,
                        last_heartbeat: now,
                    },
                );
                (false, None)
            }
        }
    }

    /// Detects an autopilot reboot from `SYSTEM_TIME.time_boot_ms` going back.
    ///
    /// Going back alone proves nothing: a flight controller keeps messages in
    /// its USB buffer while the cable is out or nobody reads the port, and
    /// they arrive after newer ones from a radio. After a long silence the
    /// clock may even be ahead of the last one heard, and the vehicle
    /// restarted all the same. What holds after every restart: the vehicle
    /// has been on for less time than it was silent. So a clock behind the one
    /// expected is a reboot when
    /// * it went back on the link it came by (a link keeps the order), or
    /// * the vehicle could have booted since it was last heard, and either the
    ///   message can't be an old one of its link, or no newer one follows, or
    /// * it stays behind further than any link is late.
    pub fn on_system_time(
        &mut self,
        link: LinkId,
        system_id: u8,
        component_id: u8,
        time_boot_ms: u32,
        now: Instant,
    ) -> Option<RegistryEvent> {
        let v = self
            .vehicles
            .get_mut(&system_id)
            .filter(|v| v.component_id == component_id)?;
        let went_back = |prev: u32| time_boot_ms.saturating_add(REBOOT_BACKSTEP_MS) < prev;
        let link_before = v.link_boot_ms.insert(link, time_boot_ms);
        let back_on_link = link_before.is_some_and(went_back);
        let behind = v.last_boot.and_then(|(newest, heard)| {
            let silence = u32::try_from(now.saturating_duration_since(heard).as_millis()).unwrap_or(u32::MAX);
            let could_have_booted = time_boot_ms <= silence.saturating_add(REBOOT_BACKSTEP_MS);
            let late = went_back(newest.saturating_add(silence));
            (went_back(newest) || (late && could_have_booted)).then_some((newest, could_have_booted))
        });
        let rebooted = behind.is_some_and(|(newest, could_have_booted)| {
            let since = *v.behind_since.get_or_insert(now);
            let stays = now.saturating_duration_since(since) >= REBOOT_CONFIRM;
            let may_be_old = link_before.is_some() && !back_on_link;
            back_on_link
                || (could_have_booted && (stays || !may_be_old))
                || (stays && newest.saturating_sub(time_boot_ms) > LINK_DELAY_MAX_MS)
        });
        if rebooted || behind.is_none() {
            v.behind_since = None;
            let newest = v
                .last_boot
                .filter(|_| !rebooted)
                .map_or(time_boot_ms, |(prev, _)| prev.max(time_boot_ms));
            v.last_boot = Some((newest, now));
        }
        // A message that was delayed on its way must not turn the uptime back.
        let reported = Duration::from_millis(time_boot_ms.into());
        let expected = v
            .uptime
            .filter(|_| !rebooted)
            .map(|(up, at)| up + now.saturating_duration_since(at));
        if let Some(check) = &mut v.restart_check {
            // A clock that is behind may be an old message from before a
            // restart. One that stays behind without being a reboot is only
            // late: a radio can get slower.
            let since = *check.first_clock.get_or_insert(now);
            let in_time =
                expected.is_none_or(|e| reported + Duration::from_millis(REBOOT_BACKSTEP_MS.into()) >= e);
            if rebooted || in_time || now.saturating_duration_since(since) >= REBOOT_CONFIRM {
                v.restart_check = None;
            }
        }
        v.uptime = Some((expected.map_or(reported, |e| e.max(reported)), now));
        rebooted.then_some(RegistryEvent::Rebooted { system_id })
    }

    /// How long ago the autopilot booted, from its last `SYSTEM_TIME`.
    pub fn uptime(&self, system_id: u8, now: Instant) -> Option<Duration> {
        let (uptime, at) = self.vehicles.get(&system_id)?.uptime?;
        Some(uptime + now.saturating_duration_since(at))
    }

    pub fn set_q_enable(&mut self, system_id: u8, enabled: bool) {
        if let Some(v) = self.vehicles.get_mut(&system_id) {
            v.q_enable = Some(enabled);
        }
    }

    /// Until the next `AUTOPILOT_VERSION` nobody knows which board this is.
    pub fn forget_unique_id(&mut self, system_id: u8) {
        if let Some(v) = self.vehicles.get_mut(&system_id) {
            v.unique_id = None;
        }
    }

    /// True if another board than the known one answered.
    pub fn set_autopilot_version(&mut self, system_id: u8, version: &AUTOPILOT_VERSION_DATA) -> bool {
        let Some(v) = self.vehicles.get_mut(&system_id) else {
            return false;
        };
        let id = unique_id(version.uid, version.uid2.as_ref());
        let swapped = v.unique_id.is_some() && id.is_some() && v.unique_id != id;
        v.firmware_version = Some(format_firmware_version(version.flight_sw_version));
        v.board_id = board_id(version.board_version);
        v.unique_id = id;
        v.capabilities = Some(version.capabilities);
        swapped
    }

    /// Forgets a closed link; vehicles heard on no other link are removed.
    pub fn remove_link(&mut self, link: LinkId) {
        for v in self.vehicles.values_mut() {
            v.links.remove(&link);
        }
        self.vehicles.retain(|_, v| !v.links.is_empty());
    }

    pub fn snapshot(&self, now: Instant, heartbeat_timeout: Duration) -> Vec<VehicleInfo> {
        self.vehicles
            .values()
            .map(|v| {
                let age = now.saturating_duration_since(v.last_heartbeat);
                VehicleInfo {
                    system_id: v.system_id,
                    component_id: v.component_id,
                    class: v.class(),
                    mav_type: v.mav_type,
                    armed: v.armed(),
                    custom_mode: v.custom_mode,
                    mode_name: v.mode_name().map(str::to_owned),
                    system_status: Some(v.system_status),
                    heartbeat_age_ms: millis(age),
                    stale: age >= heartbeat_timeout,
                    links: v.live_links(now),
                    firmware_version: v.firmware_version.clone(),
                    board_id: v.board_id,
                    unique_id: v.unique_id.clone(),
                    peripherals: v
                        .peripherals
                        .iter()
                        .map(|(comp, p)| PeripheralInfo {
                            component_id: *comp,
                            mav_type: p.mav_type,
                            heartbeat_age_ms: millis(now.saturating_duration_since(p.last_heartbeat)),
                        })
                        .collect(),
                    telemetry: VehicleTelemetry::default(),
                    mission_transfer: None,
                    param_transfer: None,
                    log_transfer: None,
                    file_transfer: None,
                    param_revision: None,
                    reboots: 0,
                    starting: false,
                    restart_unknown: v.restart_check.is_some(),
                    calibration: VehicleCalibration::default(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hb(mavtype: MavType, autopilot: MavAutopilot, custom_mode: u32, armed: bool) -> HEARTBEAT_DATA {
        let mut base_mode = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED;
        if armed {
            base_mode |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
        }
        HEARTBEAT_DATA {
            custom_mode,
            mavtype,
            autopilot,
            base_mode,
            system_status: MavState::MAV_STATE_STANDBY,
            mavlink_version: 3,
        }
    }

    const APM: MavAutopilot = MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA;
    const NONE: MavAutopilot = MavAutopilot::MAV_AUTOPILOT_INVALID;

    #[test]
    fn creates_a_vehicle_only_from_an_autopilot_heartbeat() {
        let t = Instant::now();
        let mut r = VehicleRegistry::new();
        // A gimbal speaks first: it is kept aside, not made a vehicle.
        let (alive, ev) = r.on_heartbeat(1, 1, 154, &hb(MavType::MAV_TYPE_GIMBAL, NONE, 0, false), t);
        assert!(!alive && ev.is_none());
        assert!(r.get(1).is_none());
        // A GCS heartbeat is never a vehicle.
        let (_, ev) = r.on_heartbeat(1, 255, 190, &hb(MavType::MAV_TYPE_GCS, NONE, 0, false), t);
        assert_eq!(ev, Some(RegistryEvent::GcsHeartbeat { system_id: 255 }));
        // The autopilot.
        let (alive, ev) = r.on_heartbeat(1, 1, 1, &hb(MavType::MAV_TYPE_QUADROTOR, APM, 5, true), t);
        assert!(alive);
        assert_eq!(ev, Some(RegistryEvent::NewVehicle { system_id: 1 }));
        let info = &r.snapshot(t, Duration::from_secs(3))[0];
        assert_eq!(info.class, VehicleClass::Copter);
        assert_eq!(info.mode_name.as_deref(), Some("LOITER"));
        assert!(info.armed);
        assert_eq!(info.peripherals.len(), 1, "the earlier gimbal is attached");
        assert_eq!(info.peripherals[0].component_id, 154);
    }

    #[test]
    fn peripherals_do_not_change_vehicle_state() {
        let t = Instant::now();
        let mut r = VehicleRegistry::new();
        r.on_heartbeat(1, 1, 1, &hb(MavType::MAV_TYPE_QUADROTOR, APM, 5, false), t);
        // A companion computer running its own ArduPilot-flagged component.
        let (alive, _) = r.on_heartbeat(
            1,
            1,
            191,
            &hb(MavType::MAV_TYPE_ONBOARD_CONTROLLER, APM, 0, true),
            t,
        );
        assert!(!alive);
        let v = r.get(1).unwrap();
        assert!(!v.armed());
        assert_eq!(v.mode_name(), Some("LOITER"));
    }

    #[test]
    fn a_fixed_wing_becomes_a_quadplane_once_q_enable_is_known() {
        let t = Instant::now();
        let mut r = VehicleRegistry::new();
        r.on_heartbeat(1, 1, 1, &hb(MavType::MAV_TYPE_FIXED_WING, APM, 19, false), t);
        assert_eq!(r.get(1).unwrap().class(), VehicleClass::Plane);
        r.set_q_enable(1, true);
        let v = r.get(1).unwrap();
        assert_eq!(v.class(), VehicleClass::QuadPlane);
        assert_eq!(v.mode_name(), Some("QLOITER"));
        assert_eq!(
            classify(MavType::MAV_TYPE_VTOL_TILTROTOR as u32, None),
            VehicleClass::QuadPlane
        );
    }

    #[test]
    fn classifies_rover_and_boat() {
        assert_eq!(
            classify(MavType::MAV_TYPE_GROUND_ROVER as u32, None),
            VehicleClass::Rover
        );
        assert_eq!(
            classify(MavType::MAV_TYPE_SURFACE_BOAT as u32, None),
            VehicleClass::Boat
        );
        assert_eq!(
            classify(MavType::MAV_TYPE_HEXAROTOR as u32, None),
            VehicleClass::Copter
        );
        assert_eq!(
            classify(MavType::MAV_TYPE_ANTENNA_TRACKER as u32, None),
            VehicleClass::Other
        );
    }

    #[test]
    fn is_starting_until_the_ekf_runs_or_the_time_is_up() {
        let after = |s| Some(Duration::from_secs(s));
        assert!(is_starting(after(5), false));
        assert!(is_starting(after(11), false));
        assert!(!is_starting(after(12), false));
        assert!(is_starting(after(39), true));
        assert!(!is_starting(after(40), true));
        assert!(!is_starting(None, true));
    }

    #[test]
    fn detects_a_reboot_from_system_time() {
        let t = Instant::now();
        let mut r = heard(t);
        assert_eq!(r.on_system_time(1, 1, 1, 60_000, t), None);
        assert_eq!(r.on_system_time(1, 1, 1, 61_000, t), None);
        assert_eq!(r.on_system_time(1, 1, 1, 3_000, t), REBOOTED);
        let later = t + Duration::from_secs(2);
        assert_eq!(r.uptime(1, later), Some(Duration::from_secs(5)));
        // This one was a second late.
        assert_eq!(r.on_system_time(1, 1, 1, 4_000, later), None);
        assert_eq!(r.uptime(1, later), Some(Duration::from_secs(5)));
        assert_eq!(r.uptime(2, later), None);
    }

    const REBOOTED: Option<RegistryEvent> = Some(RegistryEvent::Rebooted { system_id: 1 });

    fn heard(now: Instant) -> VehicleRegistry {
        let mut r = VehicleRegistry::new();
        r.on_heartbeat(1, 1, 1, &hb(MavType::MAV_TYPE_QUADROTOR, APM, 0, false), now);
        r
    }

    /// What a real drone did when its USB cable was plugged in again: the
    /// buffer it kept meanwhile came after newer messages from the radio.
    #[test]
    fn old_messages_from_a_usb_buffer_are_not_a_reboot() {
        const USB: LinkId = 1;
        const RADIO: LinkId = 2;
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut r = heard(t);
        assert_eq!(r.on_system_time(USB, 1, 1, 830_000, t), None);
        for s in 0..29 {
            assert_eq!(
                r.on_system_time(RADIO, 1, 1, 830_000 + s * 1000, at(u64::from(s) * 1000)),
                None
            );
        }
        let back = at(28_000);
        assert_eq!(r.on_system_time(USB, 1, 1, 853_600, back), None);
        assert_eq!(r.on_system_time(USB, 1, 1, 854_600, back), None);
        assert_eq!(r.uptime(1, back), Some(Duration::from_secs(858)));
        // Both links go on, and a slow radio may fall far behind.
        for s in 1..20 {
            let now = back + Duration::from_secs(s);
            assert_eq!(r.on_system_time(USB, 1, 1, 858_000 + s as u32 * 1000, now), None);
            assert_eq!(r.on_system_time(RADIO, 1, 1, 858_000 + s as u32 * 400, now), None);
        }
        // A real one is reported once, by whichever link hears it first.
        let now = back + Duration::from_secs(30);
        assert_eq!(r.on_system_time(RADIO, 1, 1, 5_000, now), REBOOTED);
        assert_eq!(r.on_system_time(USB, 1, 1, 5_100, now), None);
    }

    #[test]
    fn a_reboot_during_a_long_silence_is_seen() {
        // On for 40 s, unplugged for 80 s, and then on for 60 s: the clock is
        // ahead of the last one heard.
        let t = Instant::now();
        let mut r = heard(t);
        r.on_system_time(1, 1, 1, 40_000, t);
        let reboots: Vec<_> = (0..20)
            .filter(|&s| {
                let now = t + Duration::from_secs(140 + s);
                r.on_system_time(1, 1, 1, 60_000 + s as u32 * 1000, now) == REBOOTED
            })
            .collect();
        assert_eq!(reboots, [5]);

        // The same silence without a restart, for a clock 100 ppm off.
        let mut r = heard(t);
        r.on_system_time(1, 1, 1, 40_000, t);
        for s in 0..20 {
            let now = t + Duration::from_secs(3600 + s);
            assert_eq!(r.on_system_time(1, 1, 1, 3_639_640 + s as u32 * 1000, now), None);
        }
    }

    #[test]
    fn old_messages_after_a_silence_on_all_links_are_not_a_reboot() {
        const USB: LinkId = 1;
        const RADIO: LinkId = 2;
        let t = Instant::now();
        let mut r = heard(t);
        r.on_system_time(USB, 1, 1, 60_000, t);
        r.on_system_time(RADIO, 1, 1, 90_000, t + Duration::from_secs(30));
        // Nothing for 90 s. Then the USB buffer from 61 s, and live ones.
        let back = t + Duration::from_secs(120);
        assert_eq!(r.on_system_time(USB, 1, 1, 61_000, back), None);
        for s in 0..20 {
            let now = back + Duration::from_secs(s);
            assert_eq!(r.on_system_time(USB, 1, 1, 180_000 + s as u32 * 1000, now), None);
        }
    }

    #[test]
    fn a_late_radio_left_alone_is_not_a_reboot() {
        const LATE_MS: u32 = 10_000;
        let t = Instant::now();
        let mut r = heard(t);
        r.on_system_time(1, 1, 1, 300_000, t);
        for s in 0..60 {
            let now = t + Duration::from_secs(s);
            assert_eq!(
                r.on_system_time(2, 1, 1, 300_000 - LATE_MS + s as u32 * 1000, now),
                None
            );
        }
    }

    #[test]
    fn a_reboot_is_seen_on_a_link_that_is_new() {
        let t = Instant::now();
        let mut r = heard(t);
        r.on_system_time(1, 1, 1, 600_000, t);
        // Long enough silent to have booted 20 s ago.
        assert_eq!(
            r.on_system_time(2, 1, 1, 20_000, t + Duration::from_secs(30)),
            REBOOTED
        );

        // Another vehicle with the same id, on for longer than this one was
        // silent: only a clock that stays behind shows it.
        let mut r = heard(t);
        r.on_system_time(1, 1, 1, 600_000, t);
        for s in 1..=5 {
            let now = t + Duration::from_secs(s);
            assert_eq!(r.on_system_time(2, 1, 1, 200_000 + s as u32 * 1000, now), None);
        }
        assert_eq!(
            r.on_system_time(2, 1, 1, 206_000, t + Duration::from_secs(6)),
            REBOOTED
        );
    }

    #[test]
    fn after_a_silence_a_restart_is_unknown_until_the_clock_tells() {
        let h = hb(MavType::MAV_TYPE_QUADROTOR, APM, 0, false);
        let at = |t: Instant, s: u64| t + Duration::from_secs(s);
        let unknown = |r: &VehicleRegistry, now| r.snapshot(now, Duration::from_secs(5))[0].restart_unknown;
        let t = Instant::now();
        let silent_for = |s: u64| {
            let mut r = heard(t);
            r.on_heartbeat(1, 1, 1, &h, t);
            r.on_system_time(1, 1, 1, 600_000, t);
            assert!(!unknown(&r, t));
            r.on_heartbeat(1, 1, 1, &h, at(t, s));
            r
        };

        // A lost heartbeat is no silence.
        assert!(!unknown(&silent_for(2), at(t, 2)));

        // It kept running.
        let mut r = silent_for(8);
        assert!(unknown(&r, at(t, 8)));
        assert_eq!(r.on_system_time(1, 1, 1, 608_500, at(t, 8)), None);
        assert!(!unknown(&r, at(t, 8)));

        // It restarted; the answer and the end of the doubt come together.
        let mut r = silent_for(8);
        assert_eq!(r.on_system_time(1, 1, 1, 4_000, at(t, 9)), REBOOTED);
        assert!(!unknown(&r, at(t, 9)));

        // A message from before the silence tells nothing.
        let mut r = silent_for(8);
        assert_eq!(r.on_system_time(1, 1, 1, 600_500, at(t, 8)), None);
        assert!(unknown(&r, at(t, 8)));
        assert_eq!(r.on_system_time(1, 1, 1, 4_000, at(t, 9)), REBOOTED);
        assert!(!unknown(&r, at(t, 9)));

        // A radio that got slower leaves no lasting doubt.
        let mut r = silent_for(8);
        for s in 8..=13 {
            assert!(unknown(&r, at(t, s)));
            assert_eq!(
                r.on_system_time(1, 1, 1, 597_000 + s as u32 * 1000, at(t, s)),
                None
            );
        }
        assert!(!unknown(&r, at(t, 13)));

        // Without a clock there is nothing to wait for.
        let mut r = heard(t);
        r.on_heartbeat(1, 1, 1, &h, at(t, 8));
        assert!(!unknown(&r, at(t, 8)));
    }

    #[test]
    fn reads_the_board_id() {
        assert_eq!(board_id(1063 << 16), Some(1063));
        assert_eq!(board_id(0), None);
    }

    #[test]
    fn reads_the_unique_id() {
        let mut uid2 = [0u8; 18];
        uid2[..3].copy_from_slice(&[0x01, 0xAB, 0x00]);
        assert_eq!(unique_id(7, &uid2), Some(format!("01ab00{}", "0".repeat(30))));
        assert_eq!(unique_id(0x2A, &[0; 18]), Some("000000000000002a".into()));
        assert_eq!(unique_id(0, &[0; 18]), None);
    }

    #[test]
    fn formats_firmware_versions() {
        assert_eq!(format_firmware_version(0x0406_02FF), "4.6.2");
        assert_eq!(format_firmware_version(0x0407_0080), "4.7.0-beta");
        assert_eq!(format_firmware_version(0x0408_0000), "4.8.0-dev");
    }

    #[test]
    fn picks_the_most_recent_link_for_commands_and_drops_closed_links() {
        let t = Instant::now();
        let mut r = VehicleRegistry::new();
        let h = hb(MavType::MAV_TYPE_QUADROTOR, APM, 0, false);
        r.on_heartbeat(1, 1, 1, &h, t);
        r.on_heartbeat(2, 1, 1, &h, t + Duration::from_millis(100));
        assert_eq!(
            r.get(1).unwrap().command_link(t + Duration::from_millis(200)),
            Some(2)
        );
        r.remove_link(2);
        assert_eq!(
            r.get(1).unwrap().command_link(t + Duration::from_millis(200)),
            Some(1)
        );
        r.remove_link(1);
        assert!(r.get(1).is_none());
    }
}
