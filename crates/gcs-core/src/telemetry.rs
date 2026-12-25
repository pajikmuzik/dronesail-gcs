//! Telemetry aggregation: decoded messages in, typed topics out.
//!
//! Each topic keeps its latest value and the time it arrived; a snapshot
//! turns arrival times into ages. MAVLink "unknown" sentinels become `None`
//! here, so nothing downstream ever shows a sentinel as a value:
//!
//! | Field | Unknown |
//! |---|---|
//! | `GLOBAL_POSITION_INT.hdg` | `UINT16_MAX` |
//! | `GLOBAL_POSITION_INT.lat/lon/alt` | lat and lon both 0: no position yet |
//! | `GPS_RAW_INT.eph/epv` | `UINT16_MAX`; 9999 from u-blox without a fix |
//! | `GPS_RAW_INT.h_acc/v_acc` | 0; `UINT32_MAX` from u-blox without a fix |
//! | `GPS_RAW_INT.satellites_visible` | 255 |
//! | `SYS_STATUS.voltage_battery` | `UINT16_MAX` |
//! | `SYS_STATUS.current_battery`, `BATTERY_STATUS.current_battery` | −1 |
//! | `SYS_STATUS/BATTERY_STATUS.battery_remaining` | −1 |
//! | `BATTERY_STATUS.current_consumed` | −1 |
//! | `BATTERY_STATUS.temperature` | `INT16_MAX` |
//! | `RC_CHANNELS.chanN_raw` | `UINT16_MAX`; 0 while `chancount` is 0 (never set) |
//! | `RC_CHANNELS.rssi` | 255; 0 while `chancount` is 0 (no receiver) |
//! | `SERVO_OUTPUT_RAW.servoN_raw` | 0 (output not driven) and `UINT16_MAX` |
//! | `MISSION_CURRENT.total` | `UINT16_MAX`, and 0 ("not supported"; ArduPilot also sends it for a home-only mission) |
//! | `POWER_STATUS.Vcc/Vservo` | 0 |
//! | `GPS_RAW_INT/GPS2_RAW.vel`, `.cog` | `UINT16_MAX`; not meaningful without a fix (ArduPilot sends 0) |
//! | `GPS_RAW_INT/GPS2_RAW.lat/lon/alt` | not meaningful without a 2D (lat/lon) or 3D (alt) fix |
//! | `RAW_IMU/SCALED_IMU2/3` accel | all zero: no accelerometer (no IMU entry when the gyro is zero too) |
//! | `RAW_IMU/SCALED_IMU2/3` mag | all zero: no compass at that index |
//! | `RAW_IMU/SCALED_IMU2/3.temperature` | 0 |
//! | `DISTANCE_SENSOR.signal_quality` | 0 (1 = the sensor calls its signal invalid) |
//! | `OPTICAL_FLOW.ground_distance` | 0 and below (`GCS_MAVLINK::send_opticalflow` sends 0 without a height estimate) |
//!
//! The IMU and compass zero rules follow `GCS_MAVLINK::send_raw_imu` and
//! `send_scaled_imu` (ArduPilot `libraries/GCS_MAVLink/GCS_Common.cpp`):
//! a missing sensor's fields are left at zero, and a message is skipped
//! only when none of accelerometer, gyro or compass exists at that index.
//!
//! `GCS_MAVLINK::send_global_position_int` (same file) ignores that
//! `AP_AHRS::get_location` failed and sends a location that is still zero.
//!
//! `OPTICAL_FLOW.flow_x/flow_y` are not used: ArduPilot casts a rate in rad/s
//! into these whole-number fields, so they are always about 0. A proximity
//! sensor sends its sectors as `DISTANCE_SENSOR` too, with ids from
//! [`PROXIMITY_ID_START`]; those are not rangefinders and are left out.
//!
//! Only messages from the vehicle's autopilot component are aggregated;
//! a gimbal's or companion's `ATTITUDE` must not move the HUD.

use std::collections::BTreeMap;
use std::time::Instant;

use gcs_proto::dialect::{
    BATTERY_STATUS_DATA, DISTANCE_SENSOR_DATA, EKF_STATUS_REPORT_DATA, EkfStatusFlags,
    GLOBAL_POSITION_INT_DATA, GPS_RAW_INT_DATA, GPS2_RAW_DATA, GpsFixType, MavMessage, MavSysStatusSensor,
    OPTICAL_FLOW_DATA, RC_CHANNELS_DATA, SERVO_OUTPUT_RAW_DATA, SYS_STATUS_DATA,
};
use gcs_types::{
    Attitude, AttitudeSample, Battery, Compass, Ekf, EkfFlags, EkfState, GlobalPosition, Gps, GpsFix,
    GuidedTarget, Home, Imu, MissionProgress, NavController, OpticalFlow, Power, PrearmState, Rangefinder,
    RcInput, SensorHealth, ServoOutputs, SystemHealth, Terrain, VehicleTelemetry, Vfr, Vibration, Wind,
};

use crate::stats::millis;

/// An EKF variance at or above this is a warning (Mission Planner's yellow).
pub const EKF_VARIANCE_WARN: f32 = 0.5;
/// An EKF variance at or above this is bad (Mission Planner's red).
pub const EKF_VARIANCE_BAD: f32 = 0.8;

/// `PROXIMITY_SENSOR_ID_START` (ArduPilot `AP_Proximity.h`).
const PROXIMITY_ID_START: u8 = 10;
/// `DISTANCE_SENSOR.signal_quality`: the sensor's own "do not use".
const SIGNAL_INVALID: u8 = 1;

const DEG_E7: f64 = 1e-7;

/// Standard gravity, as ArduPilot's `GRAVITY_MSS`: IMU messages carry milli-g.
const GRAVITY_MPS2: f32 = 9.80665;

/// A value and when it arrived.
#[derive(Debug, Clone)]
struct Stamped<T> {
    value: T,
    at: Instant,
}

/// Topics whose `age_ms` is filled in at snapshot time.
trait Aged: Clone {
    fn with_age(self, age_ms: u32) -> Self;
}

macro_rules! aged {
    ($($t:ty),*) => {$(
        impl Aged for $t {
            fn with_age(mut self, age_ms: u32) -> Self {
                self.age_ms = age_ms;
                self
            }
        }
    )*};
}

aged!(
    Attitude,
    GlobalPosition,
    Vfr,
    Gps,
    Battery,
    SystemHealth,
    Ekf,
    RcInput,
    ServoOutputs,
    Home,
    MissionProgress,
    NavController,
    Vibration,
    Wind,
    Terrain,
    Power,
    Imu,
    Compass,
    Rangefinder,
    OpticalFlow
);

fn aged<T: Aged>(topic: &Option<Stamped<T>>, now: Instant) -> Option<T> {
    topic.as_ref().map(|s| aged_value(s, now))
}

fn aged_value<T: Aged>(s: &Stamped<T>, now: Instant) -> T {
    s.value
        .clone()
        .with_age(millis(now.saturating_duration_since(s.at)))
}

fn stamp<T>(value: T, at: Instant) -> Option<Stamped<T>> {
    Some(Stamped { value, at })
}

#[derive(Debug, Default)]
struct VehicleTopics {
    attitude: Option<Stamped<Attitude>>,
    position: Option<Stamped<GlobalPosition>>,
    vfr: Option<Stamped<Vfr>>,
    gps: Option<Stamped<Gps>>,
    battery: Option<Stamped<Battery>>,
    health: Option<Stamped<SystemHealth>>,
    ekf: Option<Stamped<Ekf>>,
    /// The vehicle restarted and its EKF has not reported since.
    ekf_awaited: bool,
    rc: Option<Stamped<RcInput>>,
    servo: Option<Stamped<ServoOutputs>>,
    home: Option<Stamped<Home>>,
    mission: Option<Stamped<MissionProgress>>,
    nav: Option<Stamped<NavController>>,
    vibration: Option<Stamped<Vibration>>,
    wind: Option<Stamped<Wind>>,
    terrain: Option<Stamped<Terrain>>,
    power: Option<Stamped<Power>>,
    gps2: Option<Stamped<Gps>>,
    imus: BTreeMap<u8, Stamped<Imu>>,
    compasses: BTreeMap<u8, Stamped<Compass>>,
    rangefinders: BTreeMap<u8, Stamped<Rangefinder>>,
    optical_flow: Option<Stamped<OpticalFlow>>,
    guided_target: Option<GuidedTarget>,
    /// Latest vehicle time since boot (from `ATTITUDE`), for message stamps.
    boot_ms: Option<u32>,
}

/// Latest telemetry per vehicle (system id).
#[derive(Debug, Default)]
pub struct TelemetryAggregator {
    vehicles: BTreeMap<u8, VehicleTopics>,
    /// Attitude samples since the last [`Self::take_attitude`].
    fresh_attitude: BTreeMap<u8, AttitudeSample>,
}

impl TelemetryAggregator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one message from the autopilot of `system_id`.
    pub fn on_message(&mut self, system_id: u8, message: &MavMessage, now: Instant) {
        let v = self.vehicles.entry(system_id).or_default();
        match message {
            MavMessage::ATTITUDE(m) => {
                v.boot_ms = Some(m.time_boot_ms);
                v.attitude = stamp(
                    Attitude {
                        roll_rad: m.roll,
                        pitch_rad: m.pitch,
                        yaw_rad: m.yaw,
                        rollspeed_radps: m.rollspeed,
                        pitchspeed_radps: m.pitchspeed,
                        yawspeed_radps: m.yawspeed,
                        age_ms: 0,
                    },
                    now,
                );
                self.fresh_attitude.insert(
                    system_id,
                    AttitudeSample {
                        system_id,
                        roll_rad: m.roll,
                        pitch_rad: m.pitch,
                        yaw_rad: m.yaw,
                    },
                );
            }
            MavMessage::GLOBAL_POSITION_INT(m) => v.position = stamp(global_position(m), now),
            MavMessage::VFR_HUD(m) => {
                v.vfr = stamp(
                    Vfr {
                        airspeed_mps: m.airspeed,
                        groundspeed_mps: m.groundspeed,
                        alt_msl_m: m.alt,
                        climb_mps: m.climb,
                        heading_deg: f32::from(m.heading).rem_euclid(360.0),
                        throttle_pct: m.throttle,
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::GPS_RAW_INT(m) => v.gps = stamp(gps(m), now),
            MavMessage::GPS2_RAW(m) => v.gps2 = stamp(gps2(m), now),
            MavMessage::RAW_IMU(m) => v.on_inertial(
                m.id,
                InertialRaw {
                    accel: [m.xacc, m.yacc, m.zacc],
                    gyro: [m.xgyro, m.ygyro, m.zgyro],
                    mag: [m.xmag, m.ymag, m.zmag],
                    temperature: m.temperature,
                },
                now,
            ),
            MavMessage::SCALED_IMU2(m) => v.on_inertial(
                1,
                InertialRaw {
                    accel: [m.xacc, m.yacc, m.zacc],
                    gyro: [m.xgyro, m.ygyro, m.zgyro],
                    mag: [m.xmag, m.ymag, m.zmag],
                    temperature: m.temperature,
                },
                now,
            ),
            MavMessage::SCALED_IMU3(m) => v.on_inertial(
                2,
                InertialRaw {
                    accel: [m.xacc, m.yacc, m.zacc],
                    gyro: [m.xgyro, m.ygyro, m.zgyro],
                    mag: [m.xmag, m.ymag, m.zmag],
                    temperature: m.temperature,
                },
                now,
            ),
            MavMessage::SYS_STATUS(m) => {
                let (battery, health) = sys_status(m, v.battery.as_ref().map(|b| &b.value));
                v.battery = stamp(battery, now);
                v.health = stamp(health, now);
            }
            MavMessage::BATTERY_STATUS(m) if m.id == 0 => {
                let merged = battery_status(m, v.battery.as_ref().map(|b| &b.value));
                // SYS_STATUS stays the clock of this topic when it is sent;
                // otherwise BATTERY_STATUS alone keeps it fresh.
                let at = match &v.battery {
                    Some(b) if v.health.is_some() => b.at,
                    _ => now,
                };
                v.battery = stamp(merged, at);
            }
            MavMessage::EKF_STATUS_REPORT(m) => {
                v.ekf = stamp(ekf(m), now);
                v.ekf_awaited = false;
            }
            MavMessage::RC_CHANNELS(m) => v.rc = stamp(rc_channels(m), now),
            // Port 0 carries outputs 1–16; other ports are further banks.
            MavMessage::SERVO_OUTPUT_RAW(m) if m.port == 0 => v.servo = stamp(servo_outputs(m), now),
            MavMessage::DISTANCE_SENSOR(m) if m.id < PROXIMITY_ID_START => {
                let value = rangefinder(m);
                v.rangefinders.insert(m.id, Stamped { value, at: now });
            }
            MavMessage::OPTICAL_FLOW(m) => v.optical_flow = stamp(optical_flow(m), now),
            MavMessage::HOME_POSITION(m) => {
                v.home = stamp(
                    Home {
                        lat_deg: f64::from(m.latitude) * DEG_E7,
                        lon_deg: f64::from(m.longitude) * DEG_E7,
                        alt_msl_m: m.altitude as f32 / 1000.0,
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::MISSION_CURRENT(m) => {
                v.mission = stamp(
                    MissionProgress {
                        seq: m.seq,
                        // 0 is what firmware without the extension field sends.
                        total: (m.total != u16::MAX && m.total != 0).then_some(m.total),
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::NAV_CONTROLLER_OUTPUT(m) => {
                v.nav = stamp(
                    NavController {
                        wp_dist_m: f32::from(m.wp_dist),
                        target_bearing_deg: f32::from(m.target_bearing).rem_euclid(360.0),
                        nav_bearing_deg: f32::from(m.nav_bearing).rem_euclid(360.0),
                        alt_error_m: m.alt_error,
                        airspeed_error_mps: m.aspd_error,
                        xtrack_error_m: m.xtrack_error,
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::VIBRATION(m) => {
                v.vibration = stamp(
                    Vibration {
                        x_mps2: m.vibration_x,
                        y_mps2: m.vibration_y,
                        z_mps2: m.vibration_z,
                        clipping: [m.clipping_0, m.clipping_1, m.clipping_2],
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::WIND(m) => {
                v.wind = stamp(
                    Wind {
                        direction_deg: m.direction.rem_euclid(360.0),
                        speed_mps: m.speed,
                        speed_z_mps: m.speed_z,
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::TERRAIN_REPORT(m) => {
                v.terrain = stamp(
                    Terrain {
                        terrain_alt_msl_m: m.terrain_height,
                        height_above_terrain_m: m.current_height,
                        pending_tiles: m.pending,
                        loaded_tiles: m.loaded,
                        age_ms: 0,
                    },
                    now,
                );
            }
            MavMessage::POWER_STATUS(m) => {
                let volts = |mv: u16| (mv != 0).then(|| f32::from(mv) / 1000.0);
                v.power = stamp(
                    Power {
                        board_v: volts(m.Vcc),
                        servo_v: volts(m.Vservo),
                        age_ms: 0,
                    },
                    now,
                );
            }
            _ => {}
        }
    }

    /// Attitude samples received since the last call (one per vehicle).
    pub fn take_attitude(&mut self) -> Vec<AttitudeSample> {
        std::mem::take(&mut self.fresh_attitude).into_values().collect()
    }

    pub fn boot_ms(&self, system_id: u8) -> Option<u32> {
        self.vehicles.get(&system_id).and_then(|v| v.boot_ms)
    }

    pub fn position(&self, system_id: u8) -> Option<GlobalPosition> {
        self.vehicles
            .get(&system_id)
            .and_then(|v| v.position.as_ref())
            .map(|p| p.value)
    }

    pub fn guided_target(&self, system_id: u8) -> Option<GuidedTarget> {
        self.vehicles.get(&system_id).and_then(|v| v.guided_target)
    }

    pub fn set_guided_target(&mut self, system_id: u8, target: Option<GuidedTarget>) {
        self.vehicles.entry(system_id).or_default().guided_target = target;
    }

    /// The vehicle restarted: what its EKF reported before is not true any more.
    pub fn forget_ekf(&mut self, system_id: u8) {
        if let Some(v) = self.vehicles.get_mut(&system_id) {
            v.ekf_awaited |= v.ekf.take().is_some();
        }
    }

    /// Whether the EKF is known not to run yet: it says so, or the vehicle
    /// restarted and it has not reported since. A vehicle whose EKF never
    /// reported is not waited for.
    pub fn ekf_starting(&self, system_id: u8) -> bool {
        self.vehicles
            .get(&system_id)
            .is_some_and(|v| v.ekf_awaited || v.ekf.as_ref().is_some_and(|e| e.value.flags.uninitialized))
    }

    pub fn remove(&mut self, system_id: u8) {
        self.vehicles.remove(&system_id);
        self.fresh_attitude.remove(&system_id);
    }

    pub fn snapshot(&self, system_id: u8, now: Instant) -> VehicleTelemetry {
        let Some(v) = self.vehicles.get(&system_id) else {
            return VehicleTelemetry::default();
        };
        VehicleTelemetry {
            attitude: aged(&v.attitude, now),
            position: aged(&v.position, now),
            vfr: aged(&v.vfr, now),
            gps: aged(&v.gps, now),
            battery: aged(&v.battery, now),
            health: aged(&v.health, now),
            ekf: aged(&v.ekf, now),
            rc: aged(&v.rc, now),
            home: aged(&v.home, now),
            mission: aged(&v.mission, now),
            nav: aged(&v.nav, now),
            vibration: aged(&v.vibration, now),
            wind: aged(&v.wind, now),
            terrain: aged(&v.terrain, now),
            power: aged(&v.power, now),
            guided_target: v.guided_target,
            gps2: aged(&v.gps2, now),
            imus: v.imus.values().map(|s| aged_value(s, now)).collect(),
            compasses: v.compasses.values().map(|s| aged_value(s, now)).collect(),
            servo: aged(&v.servo, now),
            rangefinders: v.rangefinders.values().map(|s| aged_value(s, now)).collect(),
            optical_flow: aged(&v.optical_flow, now),
        }
    }
}

fn global_position(m: &GLOBAL_POSITION_INT_DATA) -> GlobalPosition {
    let known = m.lat != 0 || m.lon != 0;
    GlobalPosition {
        lat_deg: known.then(|| f64::from(m.lat) * DEG_E7),
        lon_deg: known.then(|| f64::from(m.lon) * DEG_E7),
        alt_msl_m: known.then_some(m.alt as f32 / 1000.0),
        alt_rel_m: m.relative_alt as f32 / 1000.0,
        vel_north_mps: f32::from(m.vx) / 100.0,
        vel_east_mps: f32::from(m.vy) / 100.0,
        vel_down_mps: f32::from(m.vz) / 100.0,
        heading_deg: (m.hdg != u16::MAX).then(|| f32::from(m.hdg) / 100.0),
        age_ms: 0,
    }
}

/// The fields `GPS_RAW_INT` and `GPS2_RAW` share.
struct GpsRaw {
    fix_type: GpsFixType,
    lat: i32,
    lon: i32,
    alt_mm: i32,
    eph: u16,
    epv: u16,
    vel_cmps: u16,
    cog_cdeg: u16,
    satellites_visible: u8,
    h_acc_mm: u32,
    v_acc_mm: u32,
}

fn gps(m: &GPS_RAW_INT_DATA) -> Gps {
    gps_from(&GpsRaw {
        fix_type: m.fix_type,
        lat: m.lat,
        lon: m.lon,
        alt_mm: m.alt,
        eph: m.eph,
        epv: m.epv,
        vel_cmps: m.vel,
        cog_cdeg: m.cog,
        satellites_visible: m.satellites_visible,
        h_acc_mm: m.h_acc,
        v_acc_mm: m.v_acc,
    })
}

fn gps2(m: &GPS2_RAW_DATA) -> Gps {
    gps_from(&GpsRaw {
        fix_type: m.fix_type,
        lat: m.lat,
        lon: m.lon,
        alt_mm: m.alt,
        eph: m.eph,
        epv: m.epv,
        vel_cmps: m.vel,
        cog_cdeg: m.cog,
        satellites_visible: m.satellites_visible,
        h_acc_mm: m.h_acc,
        v_acc_mm: m.v_acc,
    })
}

/// A u-blox receiver without a fix reports a DOP of 99.99, and ArduPilot
/// passes it on unchanged (`AP_GPS_UBLOX.cpp`: `state.hdop = pvt.p_dop`).
/// Larger values, `UINT16_MAX` among them, are unknown too.
const NO_FIX_DOP: u16 = 9999;

fn gps_from(m: &GpsRaw) -> Gps {
    let known = |v: u16| v != u16::MAX;
    let dop = |v: u16| (v < NO_FIX_DOP).then(|| f32::from(v) / 100.0);
    // h_acc/v_acc are MAVLink 2 extensions: 0 means "not sent". ArduPilot
    // passes on the largest value a receiver without a fix reports.
    let acc = |mm: u32| (mm != 0 && mm != u32::MAX).then_some(mm as f32 / 1000.0);
    let fix = match m.fix_type {
        GpsFixType::GPS_FIX_TYPE_NO_GPS => GpsFix::NoGps,
        GpsFixType::GPS_FIX_TYPE_NO_FIX => GpsFix::NoFix,
        GpsFixType::GPS_FIX_TYPE_2D_FIX => GpsFix::Fix2d,
        GpsFixType::GPS_FIX_TYPE_3D_FIX => GpsFix::Fix3d,
        GpsFixType::GPS_FIX_TYPE_DGPS => GpsFix::Dgps,
        GpsFixType::GPS_FIX_TYPE_RTK_FLOAT => GpsFix::RtkFloat,
        GpsFixType::GPS_FIX_TYPE_RTK_FIXED => GpsFix::RtkFixed,
        GpsFixType::GPS_FIX_TYPE_STATIC => GpsFix::Static,
        GpsFixType::GPS_FIX_TYPE_PPP => GpsFix::Ppp,
    };
    let has_2d = !matches!(fix, GpsFix::NoGps | GpsFix::NoFix);
    let has_3d = has_2d && fix != GpsFix::Fix2d;
    Gps {
        fix,
        satellites: (m.satellites_visible != u8::MAX).then_some(m.satellites_visible),
        hdop: dop(m.eph),
        vdop: dop(m.epv),
        h_acc_m: acc(m.h_acc_mm),
        v_acc_m: acc(m.v_acc_mm),
        lat_deg: has_2d.then(|| f64::from(m.lat) * DEG_E7),
        lon_deg: has_2d.then(|| f64::from(m.lon) * DEG_E7),
        alt_msl_m: has_3d.then_some(m.alt_mm as f32 / 1000.0),
        groundspeed_mps: (has_2d && known(m.vel_cmps)).then(|| f32::from(m.vel_cmps) / 100.0),
        course_deg: (has_2d && known(m.cog_cdeg)).then(|| f32::from(m.cog_cdeg) / 100.0),
        age_ms: 0,
    }
}

/// The sensor fields `RAW_IMU` and `SCALED_IMU2/3` share: milli-g, mrad/s,
/// milligauss and centi-degrees Celsius.
struct InertialRaw {
    accel: [i16; 3],
    gyro: [i16; 3],
    mag: [i16; 3],
    temperature: i16,
}

impl VehicleTopics {
    /// Splits one IMU message into the IMU and compass of that index. A
    /// part that is all zero is a sensor the vehicle does not have.
    fn on_inertial(&mut self, index: u8, m: InertialRaw, now: Instant) {
        let present = |v: [i16; 3]| v != [0; 3];
        let scale = |v: [i16; 3], k: f32| v.map(|c| f32::from(c) * k);
        if present(m.accel) || present(m.gyro) {
            let imu = Imu {
                index,
                accel_mps2: present(m.accel).then(|| scale(m.accel, GRAVITY_MPS2 / 1000.0)),
                gyro_radps: scale(m.gyro, 1.0 / 1000.0),
                temperature_c: (m.temperature != 0).then(|| f32::from(m.temperature) / 100.0),
                age_ms: 0,
            };
            self.imus.insert(index, Stamped { value: imu, at: now });
        }
        if present(m.mag) {
            let compass = Compass {
                index,
                field_ut: scale(m.mag, 0.1),
                age_ms: 0,
            };
            self.compasses.insert(
                index,
                Stamped {
                    value: compass,
                    at: now,
                },
            );
        }
    }
}

fn remaining(pct: i8) -> Option<u8> {
    u8::try_from(pct).ok().filter(|p| *p <= 100)
}

fn amps(centiamps: i16) -> Option<f32> {
    (centiamps != -1).then(|| f32::from(centiamps) / 100.0)
}

/// Splits `SYS_STATUS` into the battery topic (keeping what only
/// `BATTERY_STATUS` knows) and the health topic.
fn sys_status(m: &SYS_STATUS_DATA, previous: Option<&Battery>) -> (Battery, SystemHealth) {
    let battery = Battery {
        voltage_v: (m.voltage_battery != u16::MAX).then(|| f32::from(m.voltage_battery) / 1000.0),
        current_a: amps(m.current_battery),
        remaining_pct: remaining(m.battery_remaining),
        consumed_mah: previous.and_then(|b| b.consumed_mah),
        temperature_c: previous.and_then(|b| b.temperature_c),
        age_ms: 0,
    };
    let present = m.onboard_control_sensors_present;
    let enabled = m.onboard_control_sensors_enabled;
    let healthy = m.onboard_control_sensors_health;
    let prearm_bit = MavSysStatusSensor::MAV_SYS_STATUS_PREARM_CHECK;
    let sensors: Vec<SensorHealth> = present
        .difference(prearm_bit)
        .iter_names()
        .map(|(name, bit)| SensorHealth {
            name: sensor_name(name),
            enabled: enabled.contains(bit),
            healthy: healthy.contains(bit),
        })
        .collect();
    let prearm = present.contains(prearm_bit).then(|| {
        if !enabled.contains(prearm_bit) {
            PrearmState::ChecksDisabled
        } else if healthy.contains(prearm_bit) {
            PrearmState::Passing
        } else {
            PrearmState::Failing
        }
    });
    let health = SystemHealth {
        load_pct: f32::from(m.load) / 10.0,
        unhealthy: sensors
            .iter()
            .filter(|s| s.enabled && !s.healthy)
            .map(|s| s.name.clone())
            .collect(),
        sensors,
        prearm,
        age_ms: 0,
    };
    (battery, health)
}

/// `MAV_SYS_STATUS_SENSOR_3D_MAG` → `3D_MAG`, `MAV_SYS_STATUS_LOGGING` → `LOGGING`.
fn sensor_name(flag: &str) -> String {
    flag.trim_start_matches("MAV_SYS_STATUS_SENSOR_")
        .trim_start_matches("MAV_SYS_STATUS_")
        .to_owned()
}

fn battery_status(m: &BATTERY_STATUS_DATA, previous: Option<&Battery>) -> Battery {
    // Cell voltages: UINT16_MAX = no cell. The pack voltage is their sum.
    let cells = m.voltages.iter().filter(|v| **v != u16::MAX);
    let total_mv: u32 = cells.clone().map(|v| u32::from(*v)).sum();
    let pack_v = (cells.count() > 0).then_some(total_mv as f32 / 1000.0);
    Battery {
        voltage_v: previous.and_then(|b| b.voltage_v).or(pack_v),
        current_a: previous.and_then(|b| b.current_a).or(amps(m.current_battery)),
        remaining_pct: previous
            .and_then(|b| b.remaining_pct)
            .or(remaining(m.battery_remaining)),
        consumed_mah: (m.current_consumed != -1).then_some(m.current_consumed as f32),
        temperature_c: (m.temperature != i16::MAX).then(|| f32::from(m.temperature) / 100.0),
        age_ms: 0,
    }
}

fn ekf(m: &EKF_STATUS_REPORT_DATA) -> Ekf {
    let f = |flag: EkfStatusFlags| m.flags.contains(flag);
    let worst = [
        m.velocity_variance,
        m.pos_horiz_variance,
        m.pos_vert_variance,
        m.compass_variance,
        m.terrain_alt_variance,
    ]
    .into_iter()
    .fold(0.0_f32, f32::max);
    let state = if worst >= EKF_VARIANCE_BAD {
        EkfState::Bad
    } else if worst >= EKF_VARIANCE_WARN {
        EkfState::Warn
    } else {
        EkfState::Ok
    };
    Ekf {
        flags: EkfFlags {
            attitude: f(EkfStatusFlags::EKF_ATTITUDE),
            velocity_horiz: f(EkfStatusFlags::EKF_VELOCITY_HORIZ),
            velocity_vert: f(EkfStatusFlags::EKF_VELOCITY_VERT),
            pos_horiz_rel: f(EkfStatusFlags::EKF_POS_HORIZ_REL),
            pos_horiz_abs: f(EkfStatusFlags::EKF_POS_HORIZ_ABS),
            pos_vert_abs: f(EkfStatusFlags::EKF_POS_VERT_ABS),
            pos_vert_agl: f(EkfStatusFlags::EKF_POS_VERT_AGL),
            const_pos_mode: f(EkfStatusFlags::EKF_CONST_POS_MODE),
            pred_pos_horiz_rel: f(EkfStatusFlags::EKF_PRED_POS_HORIZ_REL),
            pred_pos_horiz_abs: f(EkfStatusFlags::EKF_PRED_POS_HORIZ_ABS),
            uninitialized: f(EkfStatusFlags::EKF_UNINITIALIZED),
            gps_glitching: f(EkfStatusFlags::EKF_GPS_GLITCHING),
        },
        velocity_variance: m.velocity_variance,
        pos_horiz_variance: m.pos_horiz_variance,
        pos_vert_variance: m.pos_vert_variance,
        compass_variance: m.compass_variance,
        terrain_alt_variance: m.terrain_alt_variance,
        state,
        age_ms: 0,
    }
}

fn rangefinder(m: &DISTANCE_SENSOR_DATA) -> Rangefinder {
    let metres = |cm: u16| f32::from(cm) / 100.0;
    Rangefinder {
        index: m.id,
        distance_m: metres(m.current_distance),
        min_m: metres(m.min_distance),
        max_m: metres(m.max_distance),
        orientation: m.orientation as u8,
        quality_pct: (m.signal_quality > SIGNAL_INVALID).then_some(m.signal_quality),
        signal_invalid: m.signal_quality == SIGNAL_INVALID,
        age_ms: 0,
    }
}

fn optical_flow(m: &OPTICAL_FLOW_DATA) -> OpticalFlow {
    OpticalFlow {
        flow_radps: [m.flow_rate_x, m.flow_rate_y],
        compensated_radps: [m.flow_comp_m_x, m.flow_comp_m_y],
        quality: m.quality,
        ground_distance_m: (m.ground_distance > 0.0).then_some(m.ground_distance),
        age_ms: 0,
    }
}

fn servo_outputs(m: &SERVO_OUTPUT_RAW_DATA) -> ServoOutputs {
    let raw = [
        m.servo1_raw,
        m.servo2_raw,
        m.servo3_raw,
        m.servo4_raw,
        m.servo5_raw,
        m.servo6_raw,
        m.servo7_raw,
        m.servo8_raw,
        m.servo9_raw,
        m.servo10_raw,
        m.servo11_raw,
        m.servo12_raw,
        m.servo13_raw,
        m.servo14_raw,
        m.servo15_raw,
        m.servo16_raw,
    ];
    ServoOutputs {
        outputs_us: raw.map(|us| (us != 0 && us != u16::MAX).then_some(us)).to_vec(),
        age_ms: 0,
    }
}

fn rc_channels(m: &RC_CHANNELS_DATA) -> RcInput {
    let raw = [
        m.chan1_raw,
        m.chan2_raw,
        m.chan3_raw,
        m.chan4_raw,
        m.chan5_raw,
        m.chan6_raw,
        m.chan7_raw,
        m.chan8_raw,
        m.chan9_raw,
        m.chan10_raw,
        m.chan11_raw,
        m.chan12_raw,
        m.chan13_raw,
        m.chan14_raw,
        m.chan15_raw,
        m.chan16_raw,
        m.chan17_raw,
        m.chan18_raw,
    ];
    // `RC_Channels::get_valid_channel_count` counts only a receiver wired to
    // the RC input. Channels that arrive over MAVLink (`RC_CHANNELS_OVERRIDE`,
    // as from an ELRS receiver on MAVLink) are sent with a count of 0, and one
    // that was never set is 0. After the radio is lost ArduPilot keeps sending
    // the last values, so with no signal either they are not shown as live.
    let counted = m.chancount != 0;
    let count = match (counted, m.rssi) {
        (true, _) => usize::from(m.chancount),
        (false, 0) => 0,
        (false, _) => raw.len(),
    };
    RcInput {
        channels_us: raw
            .into_iter()
            .take(count)
            .take_while(|v| *v != u16::MAX && (counted || *v != 0))
            .collect(),
        // MAVLink RSSI is 0…254; 255 means unknown.
        // Without a receiver ArduPilot sends 0 channels and 0. An ELRS receiver
        // on MAVLink also gives 0 channels, but with a real signal value.
        rssi_pct: (m.rssi != u8::MAX && (m.rssi != 0 || m.chancount != 0))
            .then(|| (u16::from(m.rssi) * 100 / 254) as u8),
        // `RSSI_TYPE` 0 (ArduPilot's default) sends 255.
        maybe_old: !counted && m.rssi == u8::MAX,
        age_ms: 0,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gcs_proto::dialect::{ATTITUDE_DATA, MavSensorOrientation, POWER_STATUS_DATA};

    use super::*;

    fn agg_with(message: MavMessage, t: Instant) -> TelemetryAggregator {
        let mut agg = TelemetryAggregator::new();
        agg.on_message(1, &message, t);
        agg
    }

    #[test]
    fn position_units_and_unknown_heading() {
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
                lat: -353_632_610,
                lon: 1_491_652_300,
                alt: 230_500,
                relative_alt: 20_250,
                vx: 150,
                vy: -50,
                vz: -100,
                hdg: u16::MAX,
                ..Default::default()
            }),
            t,
        );
        let p = agg.snapshot(1, t + Duration::from_millis(300)).position.unwrap();
        assert!((p.lat_deg.unwrap() + 35.363_261).abs() < 1e-9);
        assert!((p.lon_deg.unwrap() - 149.165_230).abs() < 1e-9);
        assert_eq!(p.alt_msl_m, Some(230.5));
        assert_eq!(p.alt_rel_m, 20.25);
        assert_eq!(
            (p.vel_north_mps, p.vel_east_mps, p.vel_down_mps),
            (1.5, -0.5, -1.0)
        );
        assert_eq!(p.heading_deg, None, "UINT16_MAX is unknown, not 655.35°");
        assert_eq!(p.age_ms, 300);
    }

    #[test]
    fn a_position_of_zero_is_none_until_the_autopilot_knows_it() {
        let t = Instant::now();
        let at = |lat, lon| {
            let m = GLOBAL_POSITION_INT_DATA {
                lat,
                lon,
                hdg: 9_000,
                ..Default::default()
            };
            let agg = agg_with(MavMessage::GLOBAL_POSITION_INT(m), t);
            agg.snapshot(1, t).position.unwrap()
        };
        let p = at(0, 0);
        assert_eq!((p.lat_deg, p.lon_deg, p.alt_msl_m), (None, None, None));
        assert_eq!(p.heading_deg, Some(90.0), "the rest of the message is valid");
        // On the equator only one of them is zero.
        assert_eq!(at(0, 1_491_652_300).lat_deg, Some(0.0));
    }

    #[test]
    fn gps_sentinels_become_none() {
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::GPS_RAW_INT(GPS_RAW_INT_DATA {
                fix_type: GpsFixType::GPS_FIX_TYPE_3D_FIX,
                satellites_visible: 255,
                eph: u16::MAX,
                epv: 180,
                ..Default::default()
            }),
            t,
        );
        let g = agg.snapshot(1, t).gps.unwrap();
        assert_eq!(g.fix, GpsFix::Fix3d);
        assert_eq!(g.satellites, None);
        assert_eq!(g.hdop, None);
        assert_eq!(g.vdop, Some(1.8));
        assert_eq!(g.h_acc_m, None);
    }

    /// As recorded from a u-blox receiver indoors (Copter 4.6.0-dev).
    #[test]
    fn what_a_receiver_without_a_fix_reports_is_unknown() {
        let t = Instant::now();
        let at = |dop, acc| {
            let m = GPS_RAW_INT_DATA {
                fix_type: GpsFixType::GPS_FIX_TYPE_NO_FIX,
                eph: dop,
                epv: dop,
                h_acc: acc,
                v_acc: acc,
                ..Default::default()
            };
            agg_with(MavMessage::GPS_RAW_INT(m), t)
                .snapshot(1, t)
                .gps
                .unwrap()
        };
        let g = at(9999, u32::MAX);
        assert_eq!((g.hdop, g.vdop, g.h_acc_m, g.v_acc_m), (None, None, None, None));
        let poor = at(9998, 100_000);
        assert_eq!((poor.hdop, poor.h_acc_m), (Some(99.98), Some(100.0)));
    }

    #[test]
    fn gps_position_speed_and_course_need_a_fix() {
        let t = Instant::now();
        let raw = |fix_type| GPS_RAW_INT_DATA {
            fix_type,
            lat: -353_632_610,
            lon: 1_491_652_300,
            alt: 230_500,
            vel: u16::MAX,
            cog: 9_000,
            ..Default::default()
        };
        let no_fix = agg_with(MavMessage::GPS_RAW_INT(raw(GpsFixType::GPS_FIX_TYPE_NO_FIX)), t);
        let g = no_fix.snapshot(1, t).gps.unwrap();
        assert_eq!((g.lat_deg, g.lon_deg, g.alt_msl_m), (None, None, None));
        assert_eq!(g.course_deg, None);
        // ArduPilot sends speed and course 0 with no GPS data yet.
        let no_gps = agg_with(
            MavMessage::GPS_RAW_INT(GPS_RAW_INT_DATA {
                fix_type: GpsFixType::GPS_FIX_TYPE_NO_GPS,
                ..Default::default()
            }),
            t,
        );
        let g = no_gps.snapshot(1, t).gps.unwrap();
        assert_eq!((g.groundspeed_mps, g.course_deg), (None, None));

        let fix_2d = agg_with(MavMessage::GPS_RAW_INT(raw(GpsFixType::GPS_FIX_TYPE_2D_FIX)), t);
        let g = fix_2d.snapshot(1, t).gps.unwrap();
        assert!((g.lat_deg.unwrap() + 35.363_261).abs() < 1e-9);
        assert_eq!(g.alt_msl_m, None, "a 2D fix has no altitude");
        assert_eq!(g.groundspeed_mps, None, "UINT16_MAX is unknown");
        assert_eq!(g.course_deg, Some(90.0));
    }

    #[test]
    fn second_gps_has_its_own_topic() {
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::GPS2_RAW(GPS2_RAW_DATA {
                fix_type: GpsFixType::GPS_FIX_TYPE_RTK_FIXED,
                satellites_visible: 21,
                eph: 70,
                alt: 230_500,
                vel: 120,
                ..Default::default()
            }),
            t,
        );
        let v = agg.snapshot(1, t);
        assert!(v.gps.is_none());
        let g = v.gps2.unwrap();
        assert_eq!(
            (g.fix, g.satellites, g.hdop),
            (GpsFix::RtkFixed, Some(21), Some(0.7))
        );
        assert_eq!((g.alt_msl_m, g.groundspeed_mps), (Some(230.5), Some(1.2)));
    }

    #[test]
    fn imu_messages_become_imus_and_compasses_in_si_units() {
        use gcs_proto::dialect::{RAW_IMU_DATA, SCALED_IMU2_DATA};
        let t = Instant::now();
        let mut agg = TelemetryAggregator::new();
        agg.on_message(
            1,
            &MavMessage::RAW_IMU(RAW_IMU_DATA {
                zacc: -1000, // 1 g down
                xgyro: 250,  // 0.25 rad/s
                xmag: 200,   // 200 mG = 20 µT
                ymag: -50,
                zmag: 400,
                temperature: 4512,
                ..Default::default()
            }),
            t,
        );
        agg.on_message(
            1,
            &MavMessage::SCALED_IMU2(SCALED_IMU2_DATA {
                zacc: -998,
                ..Default::default()
            }),
            t + Duration::from_millis(100),
        );
        let v = agg.snapshot(1, t + Duration::from_millis(300));
        assert_eq!(v.imus.len(), 2);
        let imu0 = v.imus[0];
        assert_eq!(imu0.index, 0);
        let az = imu0.accel_mps2.unwrap()[2];
        assert!((az + 9.80665).abs() < 1e-4, "milli-g to m/s²: {az}");
        assert!((imu0.gyro_radps[0] - 0.25).abs() < 1e-6);
        assert_eq!(imu0.temperature_c, Some(45.12));
        assert_eq!(imu0.age_ms, 300);
        // The second IMU: still gyro reads zero, temperature 0 is "not sent",
        // and its zero magnetometer is a compass the vehicle does not have.
        let imu1 = v.imus[1];
        assert_eq!(
            (imu1.index, imu1.gyro_radps, imu1.temperature_c),
            (1, [0.0; 3], None)
        );
        assert_eq!(imu1.age_ms, 200);
        assert_eq!(v.compasses.len(), 1);
        let c = v.compasses[0];
        assert_eq!(c.index, 0);
        assert_eq!(c.field_ut, [20.0, -5.0, 40.0]);
    }

    #[test]
    fn an_imu_message_with_only_a_compass_has_no_imu() {
        use gcs_proto::dialect::SCALED_IMU3_DATA;
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::SCALED_IMU3(SCALED_IMU3_DATA {
                xmag: 100,
                ..Default::default()
            }),
            t,
        );
        let v = agg.snapshot(1, t);
        assert!(v.imus.is_empty(), "zero accel and gyro: no IMU at index 2");
        assert_eq!(v.compasses.iter().map(|c| c.index).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn battery_merges_sys_status_and_battery_status() {
        let t = Instant::now();
        let mut agg = TelemetryAggregator::new();
        agg.on_message(
            1,
            &MavMessage::SYS_STATUS(SYS_STATUS_DATA {
                voltage_battery: 12_600,
                current_battery: -1,
                battery_remaining: -1,
                ..Default::default()
            }),
            t,
        );
        let mut voltages = [u16::MAX; 10];
        voltages[..3].copy_from_slice(&[4200, 4200, 4200]);
        agg.on_message(
            1,
            &MavMessage::BATTERY_STATUS(BATTERY_STATUS_DATA {
                id: 0,
                voltages,
                current_battery: 1250,
                current_consumed: 420,
                battery_remaining: 87,
                temperature: i16::MAX,
                ..Default::default()
            }),
            t + Duration::from_millis(100),
        );
        let b = agg.snapshot(1, t + Duration::from_millis(100)).battery.unwrap();
        assert_eq!(b.voltage_v, Some(12.6), "SYS_STATUS voltage wins");
        assert_eq!(
            b.current_a,
            Some(12.5),
            "unknown in SYS_STATUS, known in BATTERY_STATUS"
        );
        assert_eq!(b.remaining_pct, Some(87));
        assert_eq!(b.consumed_mah, Some(420.0));
        assert_eq!(b.temperature_c, None);
        assert_eq!(b.age_ms, 100, "aged from SYS_STATUS");
    }

    #[test]
    fn unhealthy_sensors_are_named() {
        let t = Instant::now();
        let sensors = MavSysStatusSensor::MAV_SYS_STATUS_SENSOR_3D_GYRO
            | MavSysStatusSensor::MAV_SYS_STATUS_SENSOR_3D_MAG;
        let agg = agg_with(
            MavMessage::SYS_STATUS(SYS_STATUS_DATA {
                onboard_control_sensors_present: sensors,
                onboard_control_sensors_enabled: sensors,
                onboard_control_sensors_health: MavSysStatusSensor::MAV_SYS_STATUS_SENSOR_3D_GYRO,
                load: 455,
                ..Default::default()
            }),
            t,
        );
        let h = agg.snapshot(1, t).health.unwrap();
        assert_eq!(h.unhealthy, vec!["3D_MAG".to_owned()]);
        assert_eq!(h.load_pct, 45.5);
        assert_eq!(h.prearm, None, "no pre-arm bit, no pre-arm state");
    }

    #[test]
    fn sensor_list_and_prearm_state_follow_the_bits() {
        use MavSysStatusSensor as S;
        let t = Instant::now();
        let status = |enabled: S, health: S| {
            let agg = agg_with(
                MavMessage::SYS_STATUS(SYS_STATUS_DATA {
                    onboard_control_sensors_present: S::MAV_SYS_STATUS_SENSOR_GPS
                        | S::MAV_SYS_STATUS_LOGGING
                        | S::MAV_SYS_STATUS_PREARM_CHECK,
                    onboard_control_sensors_enabled: enabled,
                    onboard_control_sensors_health: health,
                    ..Default::default()
                }),
                t,
            );
            agg.snapshot(1, t).health.unwrap()
        };

        let all = S::MAV_SYS_STATUS_SENSOR_GPS | S::MAV_SYS_STATUS_LOGGING | S::MAV_SYS_STATUS_PREARM_CHECK;
        let h = status(all, S::MAV_SYS_STATUS_LOGGING);
        assert_eq!(
            h.sensors,
            vec![
                SensorHealth {
                    name: "GPS".into(),
                    enabled: true,
                    healthy: false
                },
                SensorHealth {
                    name: "LOGGING".into(),
                    enabled: true,
                    healthy: true
                },
            ],
            "the pre-arm bit is not listed as a sensor"
        );
        assert_eq!(h.unhealthy, vec!["GPS".to_owned()]);
        assert_eq!(h.prearm, Some(PrearmState::Failing));

        assert_eq!(status(all, all).prearm, Some(PrearmState::Passing));
        let checks_off = status(S::MAV_SYS_STATUS_SENSOR_GPS, S::MAV_SYS_STATUS_SENSOR_GPS);
        assert_eq!(checks_off.prearm, Some(PrearmState::ChecksDisabled));
        assert!(
            checks_off.unhealthy.is_empty(),
            "a disabled sensor is not unhealthy"
        );
        assert!(!checks_off.sensors[1].enabled);
    }

    #[test]
    fn ekf_state_follows_the_worst_variance() {
        let t = Instant::now();
        let report = |v: f32| {
            MavMessage::EKF_STATUS_REPORT(EKF_STATUS_REPORT_DATA {
                compass_variance: v,
                flags: EkfStatusFlags::EKF_ATTITUDE | EkfStatusFlags::EKF_POS_HORIZ_ABS,
                ..Default::default()
            })
        };
        assert_eq!(
            agg_with(report(0.1), t).snapshot(1, t).ekf.unwrap().state,
            EkfState::Ok
        );
        assert_eq!(
            agg_with(report(0.6), t).snapshot(1, t).ekf.unwrap().state,
            EkfState::Warn
        );
        let bad = agg_with(report(0.9), t).snapshot(1, t).ekf.unwrap();
        assert_eq!(bad.state, EkfState::Bad);
        assert!(bad.flags.attitude && bad.flags.pos_horiz_abs && !bad.flags.gps_glitching);
    }

    #[test]
    fn rc_channels_stop_at_chancount_and_rssi_255_is_unknown() {
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
                chancount: 3,
                chan1_raw: 1500,
                chan2_raw: 1100,
                chan3_raw: 1900,
                chan4_raw: 1500,
                rssi: 255,
                ..Default::default()
            }),
            t,
        );
        let rc = agg.snapshot(1, t).rc.unwrap();
        assert_eq!(rc.channels_us, vec![1500, 1100, 1900]);
        assert_eq!(rc.rssi_pct, None);
        let full = agg_with(
            MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
                rssi: 254,
                ..Default::default()
            }),
            t,
        );
        assert_eq!(full.snapshot(1, t).rc.unwrap().rssi_pct, Some(100));
        // No channels and 0: no receiver. Channels and 0: a lost signal.
        for (chancount, rssi_pct) in [(0, None), (16, Some(0))] {
            let zero = agg_with(
                MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
                    chancount,
                    rssi: 0,
                    ..Default::default()
                }),
                t,
            );
            assert_eq!(zero.snapshot(1, t).rc.unwrap().rssi_pct, rssi_pct);
        }
    }

    /// As a real ELRS receiver on MAVLink gave them: values, but a count of 0.
    #[test]
    fn rc_channels_over_mavlink_are_shown_without_a_count() {
        let t = Instant::now();
        let channels = |rssi| {
            let message = MavMessage::RC_CHANNELS(RC_CHANNELS_DATA {
                chancount: 0,
                chan1_raw: 989,
                chan2_raw: 1498,
                chan3_raw: 1500,
                chan4_raw: 1500,
                rssi,
                ..Default::default()
            });
            agg_with(message, t).snapshot(1, t).rc.unwrap()
        };
        // Channels never set are 0 and are left out.
        assert_eq!(channels(254).channels_us, vec![989, 1498, 1500, 1500]);
        assert!(!channels(254).maybe_old);
        // The signal is not known: shown, but marked, they may be the last ones.
        assert_eq!(channels(255).channels_us, vec![989, 1498, 1500, 1500]);
        assert!(channels(255).maybe_old);
        // No signal: ArduPilot repeats the last values, they are not live.
        assert!(channels(0).channels_us.is_empty());
    }

    #[test]
    fn servo_outputs_zero_is_not_driven_and_only_port_0_counts() {
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::SERVO_OUTPUT_RAW(SERVO_OUTPUT_RAW_DATA {
                servo1_raw: 1100,
                servo2_raw: 0,
                servo3_raw: u16::MAX,
                servo16_raw: 1900,
                ..Default::default()
            }),
            t,
        );
        let servo = agg.snapshot(1, t).servo.unwrap();
        assert_eq!(servo.outputs_us.len(), 16);
        assert_eq!(&servo.outputs_us[..3], &[Some(1100), None, None]);
        assert_eq!(servo.outputs_us[15], Some(1900));
        let other_bank = agg_with(
            MavMessage::SERVO_OUTPUT_RAW(SERVO_OUTPUT_RAW_DATA {
                port: 1,
                servo1_raw: 1500,
                ..Default::default()
            }),
            t,
        );
        assert_eq!(other_bank.snapshot(1, t).servo, None);
    }

    #[test]
    fn rangefinders_by_id_without_proximity_sectors() {
        let t = Instant::now();
        let sensor = |id: u8, cm: u16, signal_quality: u8| {
            MavMessage::DISTANCE_SENSOR(DISTANCE_SENSOR_DATA {
                id,
                current_distance: cm,
                min_distance: 20,
                max_distance: 700,
                orientation: MavSensorOrientation::MAV_SENSOR_ROTATION_PITCH_270,
                signal_quality,
                ..Default::default()
            })
        };
        let mut agg = agg_with(sensor(1, 345, 0), t);
        agg.on_message(1, &sensor(0, 1000, 80), t);
        agg.on_message(1, &sensor(PROXIMITY_ID_START, 50, 0), t);
        let list = agg.snapshot(1, t + Duration::from_millis(300)).rangefinders;
        assert_eq!(list.iter().map(|r| r.index).collect::<Vec<_>>(), [0, 1]);
        assert_eq!((list[0].distance_m, list[0].quality_pct), (10.0, Some(80)));
        assert_eq!((list[1].distance_m, list[1].quality_pct), (3.45, None));
        assert_eq!(
            (list[1].min_m, list[1].max_m, list[1].orientation),
            (0.2, 7.0, 25)
        );
        assert_eq!(list[1].age_ms, 300);
        assert!(!list[1].signal_invalid, "unknown is not invalid");
        agg.on_message(1, &sensor(1, 345, SIGNAL_INVALID), t);
        let second = agg.snapshot(1, t).rangefinders[1];
        assert!(second.signal_invalid);
        assert_eq!(second.quality_pct, None);
    }

    #[test]
    fn optical_flow_uses_the_rate_fields_and_zero_height_is_unknown() {
        let t = Instant::now();
        let mut m = OPTICAL_FLOW_DATA {
            flow_rate_x: 0.25,
            flow_rate_y: -0.5,
            flow_comp_m_x: 0.05,
            flow_comp_m_y: -0.1,
            quality: 180,
            ground_distance: 0.0,
            ..Default::default()
        };
        let flow = agg_with(MavMessage::OPTICAL_FLOW(m.clone()), t)
            .snapshot(1, t)
            .optical_flow
            .unwrap();
        assert_eq!(flow.flow_radps, [0.25, -0.5]);
        assert_eq!(flow.compensated_radps, [0.05, -0.1]);
        assert_eq!((flow.quality, flow.ground_distance_m), (180, None));
        m.ground_distance = 2.5;
        let flow = agg_with(MavMessage::OPTICAL_FLOW(m), t)
            .snapshot(1, t)
            .optical_flow;
        assert_eq!(flow.unwrap().ground_distance_m, Some(2.5));
    }

    #[test]
    fn power_zero_is_unknown() {
        let t = Instant::now();
        let agg = agg_with(
            MavMessage::POWER_STATUS(POWER_STATUS_DATA {
                Vcc: 5012,
                Vservo: 0,
                ..Default::default()
            }),
            t,
        );
        let p = agg.snapshot(1, t).power.unwrap();
        assert_eq!(p.board_v, Some(5.012));
        assert_eq!(p.servo_v, None);
    }

    #[test]
    fn attitude_feeds_the_fast_stream_once() {
        let t = Instant::now();
        let mut agg = agg_with(
            MavMessage::ATTITUDE(ATTITUDE_DATA {
                time_boot_ms: 1234,
                roll: 0.1,
                pitch: -0.2,
                yaw: 3.0,
                ..Default::default()
            }),
            t,
        );
        let samples = agg.take_attitude();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].roll_rad, 0.1);
        assert!(agg.take_attitude().is_empty(), "taken");
        assert_eq!(agg.boot_ms(1), Some(1234));
    }

    #[test]
    fn unknown_vehicle_has_no_topics() {
        let agg = TelemetryAggregator::new();
        assert_eq!(agg.snapshot(7, Instant::now()), VehicleTelemetry::default());
    }
}
