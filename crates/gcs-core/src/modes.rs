//! ArduPilot flight mode numbers and names, per vehicle family.
//!
//! Source: ArduPilot master d0846bf (2026-12-11), the `enum Number` lists in
//! `ArduCopter/mode.h`, `ArduPlane/mode.h` and `Rover/mode.h`. Names are the
//! enum tokens, except Plane's `FLY_BY_WIRE_A/B`, which ArduPilot itself (and
//! pymavlink) call `FBWA`/`FBWB`. The heartbeat carries the number in
//! `custom_mode` when `MAV_MODE_FLAG_CUSTOM_MODE_ENABLED` is set.

use gcs_types::VehicleClass;

const COPTER: &[(u32, &str)] = &[
    (0, "STABILIZE"),
    (1, "ACRO"),
    (2, "ALT_HOLD"),
    (3, "AUTO"),
    (4, "GUIDED"),
    (5, "LOITER"),
    (6, "RTL"),
    (7, "CIRCLE"),
    (9, "LAND"),
    (11, "DRIFT"),
    (13, "SPORT"),
    (14, "FLIP"),
    (15, "AUTOTUNE"),
    (16, "POSHOLD"),
    (17, "BRAKE"),
    (18, "THROW"),
    (19, "AVOID_ADSB"),
    (20, "GUIDED_NOGPS"),
    (21, "SMART_RTL"),
    (22, "FLOWHOLD"),
    (23, "FOLLOW"),
    (24, "ZIGZAG"),
    (25, "SYSTEMID"),
    (26, "AUTOROTATE"),
    (27, "AUTO_RTL"),
    (28, "TURTLE"),
];

/// Plane and QuadPlane share one table; the Q modes exist only on QuadPlane.
const PLANE: &[(u32, &str)] = &[
    (0, "MANUAL"),
    (1, "CIRCLE"),
    (2, "STABILIZE"),
    (3, "TRAINING"),
    (4, "ACRO"),
    (5, "FBWA"),
    (6, "FBWB"),
    (7, "CRUISE"),
    (8, "AUTOTUNE"),
    (10, "AUTO"),
    (11, "RTL"),
    (12, "LOITER"),
    (13, "TAKEOFF"),
    (14, "AVOID_ADSB"),
    (15, "GUIDED"),
    (16, "INITIALISING"),
    (17, "QSTABILIZE"),
    (18, "QHOVER"),
    (19, "QLOITER"),
    (20, "QLAND"),
    (21, "QRTL"),
    (22, "QAUTOTUNE"),
    (23, "QACRO"),
    (24, "THERMAL"),
    (25, "LOITER_ALT_QLAND"),
    (26, "AUTOLAND"),
    (27, "GLIDE"),
];

/// Rover and Boat run the same firmware and modes.
const ROVER: &[(u32, &str)] = &[
    (0, "MANUAL"),
    (1, "ACRO"),
    (3, "STEERING"),
    (4, "HOLD"),
    (5, "LOITER"),
    (6, "FOLLOW"),
    (7, "SIMPLE"),
    (8, "DOCK"),
    (9, "CIRCLE"),
    (10, "AUTO"),
    (11, "RTL"),
    (12, "SMART_RTL"),
    (15, "GUIDED"),
    (16, "INITIALISING"),
];

/// The mode table for a vehicle family, if we have one.
pub fn table(class: VehicleClass) -> Option<&'static [(u32, &'static str)]> {
    match class {
        VehicleClass::Copter => Some(COPTER),
        VehicleClass::Plane | VehicleClass::QuadPlane => Some(PLANE),
        VehicleClass::Rover | VehicleClass::Boat => Some(ROVER),
        VehicleClass::Sub | VehicleClass::Other => None,
    }
}

/// Name of `custom_mode` for this vehicle family; `None` if unknown.
pub fn mode_name(class: VehicleClass, custom_mode: u32) -> Option<&'static str> {
    table(class)?
        .iter()
        .find(|(n, _)| *n == custom_mode)
        .map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_names_per_family() {
        assert_eq!(mode_name(VehicleClass::Copter, 5), Some("LOITER"));
        assert_eq!(mode_name(VehicleClass::Plane, 5), Some("FBWA"));
        assert_eq!(mode_name(VehicleClass::QuadPlane, 19), Some("QLOITER"));
        assert_eq!(mode_name(VehicleClass::Rover, 4), Some("HOLD"));
        assert_eq!(mode_name(VehicleClass::Boat, 10), Some("AUTO"));
        assert_eq!(mode_name(VehicleClass::Copter, 8), None, "8 is unused in Copter");
        assert_eq!(mode_name(VehicleClass::Sub, 0), None);
    }

    #[test]
    fn tables_have_unique_numbers() {
        for class in [VehicleClass::Copter, VehicleClass::Plane, VehicleClass::Rover] {
            let t = table(class).unwrap();
            let mut numbers: Vec<_> = t.iter().map(|(n, _)| n).collect();
            numbers.dedup();
            assert_eq!(numbers.len(), t.len(), "{class:?}");
        }
    }
}
