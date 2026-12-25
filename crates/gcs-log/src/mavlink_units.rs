//! Units of the telemetry fields ArduPilot streams.
//!
//! A `.tlog` holds numbers as MAVLink sends them (1e-7 degrees, millimetres,
//! "65535 = unknown") and, unlike a DataFlash log, does not say so. This table
//! follows <https://mavlink.io/en/messages/common.html>. Fields that are not
//! here are plotted as sent, without a unit.

/// How to turn a sent number into a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Unit {
    /// Empty for a ratio.
    pub name: &'static str,
    pub scale: f64,
    /// The number that means "unknown".
    pub unknown: Option<f64>,
}

const U16: Option<f64> = Some(65535.0);
const I16: Option<f64> = Some(32767.0);
const NEG: Option<f64> = Some(-1.0);

const fn unit(name: &'static str, scale: f64, unknown: Option<f64>) -> Option<Unit> {
    Some(Unit { name, scale, unknown })
}

/// `field` without the index of a list.
pub(crate) fn lookup(message: &str, field: &str) -> Option<Unit> {
    match (message, field) {
        ("ATTITUDE", "roll" | "pitch" | "yaw") | ("AHRS2" | "SIMSTATE", "roll" | "pitch" | "yaw") => {
            unit("rad", 1.0, None)
        }
        ("ATTITUDE", "rollspeed" | "pitchspeed" | "yawspeed") => unit("rad/s", 1.0, None),
        (
            "GLOBAL_POSITION_INT" | "GPS_RAW_INT" | "GPS2_RAW" | "AHRS2" | "SIMSTATE",
            "lat" | "lon" | "lng",
        ) => unit("deg", 1e-7, None),
        ("AHRS2", "altitude") | ("VFR_HUD", "alt") => unit("m", 1.0, None),
        ("GLOBAL_POSITION_INT", "alt" | "relative_alt")
        | ("GPS_RAW_INT" | "GPS2_RAW", "alt" | "alt_ellipsoid" | "h_acc" | "v_acc") => unit("m", 1e-3, None),
        ("GPS_RAW_INT" | "GPS2_RAW", "vel_acc") => unit("m/s", 1e-3, None),
        ("GLOBAL_POSITION_INT", "vx" | "vy" | "vz") => unit("m/s", 0.01, None),
        ("GLOBAL_POSITION_INT", "hdg") | ("GPS_RAW_INT" | "GPS2_RAW", "cog") => unit("deg", 0.01, U16),
        ("GPS_RAW_INT" | "GPS2_RAW", "vel") => unit("m/s", 0.01, U16),
        ("GPS_RAW_INT" | "GPS2_RAW", "eph" | "epv") => unit("", 0.01, U16),
        ("GPS_RAW_INT" | "GPS2_RAW", "satellites_visible") => unit("satellites", 1.0, Some(255.0)),
        ("VFR_HUD", "airspeed" | "groundspeed" | "climb")
        | ("LOCAL_POSITION_NED", "vx" | "vy" | "vz")
        | ("WIND", "speed" | "speed_z")
        | ("NAV_CONTROLLER_OUTPUT", "aspd_error") => unit("m/s", 1.0, None),
        ("VFR_HUD", "heading")
        | ("WIND", "direction")
        | ("NAV_CONTROLLER_OUTPUT", "nav_roll" | "nav_pitch" | "nav_bearing" | "target_bearing") => {
            unit("deg", 1.0, None)
        }
        ("VFR_HUD", "throttle") => unit("%", 1.0, None),
        ("LOCAL_POSITION_NED", "x" | "y" | "z")
        | ("NAV_CONTROLLER_OUTPUT", "alt_error" | "xtrack_error" | "wp_dist")
        | ("RANGEFINDER", "distance") => unit("m", 1.0, None),
        ("RANGEFINDER", "voltage") => unit("V", 1.0, None),
        ("DISTANCE_SENSOR", "current_distance" | "min_distance" | "max_distance") => unit("m", 0.01, None),
        ("SYS_STATUS", "voltage_battery") | ("BATTERY_STATUS", "voltages") => unit("V", 1e-3, U16),
        // Cells 11 to 14 are 0 when there are none.
        ("BATTERY_STATUS", "voltages_ext") => unit("V", 1e-3, Some(0.0)),
        ("SYS_STATUS" | "BATTERY_STATUS", "current_battery") => unit("A", 0.01, NEG),
        ("SYS_STATUS" | "BATTERY_STATUS", "battery_remaining") => unit("%", 1.0, NEG),
        ("SYS_STATUS", "load") => unit("%", 0.1, None),
        ("BATTERY_STATUS", "temperature") => unit("degC", 0.01, I16),
        ("BATTERY_STATUS", "current_consumed") => unit("mAh", 1.0, NEG),
        ("POWER_STATUS" | "HWSTATUS", "Vcc" | "Vservo") => unit("V", 1e-3, None),
        ("RC_CHANNELS" | "RC_CHANNELS_RAW", "rssi") => unit("", 1.0, Some(255.0)),
        ("RC_CHANNELS" | "RC_CHANNELS_RAW", f) if f.starts_with("chan") && f.ends_with("_raw") => {
            unit("us", 1.0, U16)
        }
        ("SERVO_OUTPUT_RAW", f) if f.starts_with("servo") => unit("us", 1.0, U16),
        ("SCALED_IMU" | "SCALED_IMU2" | "SCALED_IMU3", "xacc" | "yacc" | "zacc") => {
            // Thousandths of standard gravity.
            unit("m/s/s", 9.80665e-3, None)
        }
        ("SCALED_IMU" | "SCALED_IMU2" | "SCALED_IMU3", "xgyro" | "ygyro" | "zgyro") => {
            unit("rad/s", 1e-3, None)
        }
        ("SCALED_IMU" | "SCALED_IMU2" | "SCALED_IMU3", "xmag" | "ymag" | "zmag") => unit("Gauss", 1e-3, None),
        // 0 means the sensor has no thermometer.
        ("SCALED_IMU" | "SCALED_IMU2" | "SCALED_IMU3", "temperature") => unit("degC", 0.01, Some(0.0)),
        ("SCALED_PRESSURE" | "SCALED_PRESSURE2", "press_abs" | "press_diff") => unit("Pa", 100.0, None),
        ("SCALED_PRESSURE" | "SCALED_PRESSURE2", "temperature") => unit("degC", 0.01, None),
        ("VIBRATION", "vibration_x" | "vibration_y" | "vibration_z") => unit("m/s/s", 1.0, None),
        (m, "voltage") if m.starts_with("ESC_TELEMETRY_") => unit("V", 0.01, None),
        (m, "current") if m.starts_with("ESC_TELEMETRY_") => unit("A", 0.01, None),
        (m, "rpm") if m.starts_with("ESC_TELEMETRY_") => unit("rpm", 1.0, None),
        (m, "temperature") if m.starts_with("ESC_TELEMETRY_") => unit("degC", 1.0, None),
        (m, "totalcurrent") if m.starts_with("ESC_TELEMETRY_") => unit("mAh", 1.0, None),
        _ => None,
    }
}

/// The field that tells several sensors of one message apart.
pub(crate) fn instance_field(message: &str) -> Option<&'static str> {
    match message {
        "BATTERY_STATUS" | "DISTANCE_SENSOR" => Some("id"),
        "SERVO_OUTPUT_RAW" => Some("port"),
        "NAMED_VALUE_FLOAT" | "NAMED_VALUE_INT" => Some("name"),
        _ => None,
    }
}
