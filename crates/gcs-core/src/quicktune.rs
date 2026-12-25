//! ArduPilot's QuickTune script (`VTOL-quicktune.lua`) for Copter, ADR 0029.
//!
//! Copter has no QuickTune of its own, only this applet. It belongs to a
//! release: 4.6 and newer stop a tune when the attitude error gets too large,
//! 4.5 does not. No network here; the shell downloads.

use gcs_types::{
    FileChange, FileChangeResult, FileError, FileListResult, QuickTuneOffer, QuickTuneScript, VehicleClass,
    VehicleInfo,
};
use sha2::{Digest, Sha256};

use crate::driver::{DriverError, GcsHandle};

const SOURCE: &str = "https://raw.githubusercontent.com/ArduPilot/ardupilot";
const IN_REPOSITORY: &str = "libraries/AP_Scripting/applets/VTOL-quicktune.lua";
pub const FILE_NAME: &str = "VTOL-quicktune.lua";
/// The known ones have about 20 kB.
pub const MAX_BYTES: u32 = 64 * 1024;

/// One series of releases with the same script.
struct Series {
    major: u8,
    minor: u8,
    /// The newest release checked.
    patch: u8,
    sha256: &'static str,
}

/// Every release from x.y.0 to the patch given has this file (compared
/// 2026-12-24). Oldest first.
const KNOWN: [Series; 3] = [
    Series {
        major: 4,
        minor: 5,
        patch: 7,
        sha256: "bf425943ff755ad54ef5e962ad0f6796b22be993d6e880d805211ce85f2aeb45",
    },
    Series {
        major: 4,
        minor: 6,
        patch: 3,
        sha256: "e5995e44080f5c7a2c2a8fdf6f013b783992221d6460b5a9fdba7f20d5d2f684",
    },
    Series {
        major: 4,
        minor: 7,
        patch: 3,
        sha256: "2441617156744de998c19fbc2cab40564f80c1ed66bea3d4ca7ff979e0833256",
    },
];

fn known(major: u8, minor: u8, patch: u8) -> Option<&'static Series> {
    KNOWN
        .iter()
        .find(|s| (s.major, s.minor) == (major, minor) && patch <= s.patch)
}

fn script(major: u8, minor: u8, patch: u8, for_development: bool) -> QuickTuneScript {
    let release = format!("Copter-{major}.{minor}.{patch}");
    QuickTuneScript {
        url: format!("{SOURCE}/{release}/{IN_REPOSITORY}"),
        known: known(major, minor, patch).is_some(),
        release,
        for_development,
    }
}

/// "4.7.3" or "4.8.0-dev", as [`crate::vehicles::format_firmware_version`] writes it.
fn parse_version(version: &str) -> Option<([u8; 3], bool)> {
    let (numbers, development) = match version.split_once('-') {
        Some((numbers, _)) => (numbers, true),
        None => (version, false),
    };
    let mut parts = numbers.split('.').map(|n| n.parse::<u8>().ok());
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((parsed, development))
}

/// The script for a vehicle.
pub fn offer(vehicle: &VehicleInfo) -> QuickTuneOffer {
    if vehicle.class == VehicleClass::Copter {
        offer_for(vehicle.firmware_version.as_deref())
    } else {
        QuickTuneOffer::NotCopter
    }
}

/// What was chosen for `before` still holds for `now`: no other board, other
/// firmware or restart in between.
pub fn same_board(before: &VehicleInfo, now: &VehicleInfo) -> bool {
    before.unique_id == now.unique_id
        && before.firmware_version == now.firmware_version
        && before.reboots == now.reboots
}

/// The script of the vehicle's own release. Firmware that is not a release
/// gets the newest known of its series, else the newest of all, because its
/// own may not be published.
pub fn offer_for(copter_version: Option<&str>) -> QuickTuneOffer {
    let Some(([major, minor, patch], development)) = copter_version.and_then(parse_version) else {
        return QuickTuneOffer::UnknownFirmware;
    };
    let [oldest, .., newest] = &KNOWN;
    if (major, minor) < (oldest.major, oldest.minor) {
        return QuickTuneOffer::TooOld;
    }
    let script = if development {
        let same = KNOWN.iter().find(|s| (s.major, s.minor) == (major, minor));
        let s = same.unwrap_or(newest);
        script(s.major, s.minor, s.patch, true)
    } else {
        script(major, minor, patch, false)
    };
    QuickTuneOffer::Script { script }
}

/// Whether `data` is the script offered. For a release the app does not know,
/// only that it is a QuickTune script at all.
pub fn is_script(offered: &QuickTuneScript, data: &[u8]) -> bool {
    let version = offered.release.strip_prefix("Copter-").and_then(parse_version);
    let Some(([major, minor, patch], _)) = version else {
        return false;
    };
    if let Some(series) = known(major, minor, patch) {
        let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        return hash == series.sha256;
    }
    data.len() <= MAX_BYTES as usize
        && std::str::from_utf8(data).is_ok_and(|text| {
            [r#"PARAM_TABLE_PREFIX = "QUIK_""#, "QUIK_RC_FUNC", "QUIK_ENABLE"]
                .iter()
                .all(|part| text.contains(part))
        })
}

/// Flight controllers keep scripts in `/APM/scripts`, the simulator in
/// `/scripts` (`SCRIPTING_DIRECTORY`).
fn scripts_folder(files: &[gcs_types::VehicleFile]) -> String {
    files
        .iter()
        .find(|f| f.is_dir && f.name.eq_ignore_ascii_case("apm"))
        .map_or_else(|| "/scripts".to_owned(), |apm| format!("/{}/scripts", apm.name))
}

/// Puts the script on the vehicle; the upload reads it back and compares.
/// Without `replace`, one that is there stays (`FileError::Exists`). Refused
/// while armed, like every upload.
pub async fn install(
    gcs: &GcsHandle,
    system_id: u8,
    data: Vec<u8>,
    replace: bool,
) -> Result<Result<(), FileError>, DriverError> {
    let card = match gcs.list_files(system_id, "/".into()).await? {
        FileListResult::Done { files } => files,
        FileListResult::Failed { error } => return Ok(Err(error)),
    };
    let folder = scripts_folder(&card);
    match gcs.list_files(system_id, folder.clone()).await? {
        FileListResult::Done { .. } => {}
        FileListResult::Failed {
            error: FileError::NotFound,
        } => {
            let change = FileChange::CreateFolder { path: folder.clone() };
            if let FileChangeResult::Failed { error, .. } = gcs.change_files(system_id, change).await? {
                return Ok(Err(error));
            }
        }
        FileListResult::Failed { error } => return Ok(Err(error)),
    }
    let path = format!("{folder}/{FILE_NAME}");
    Ok(match gcs.upload_file(system_id, path, data, replace).await? {
        FileChangeResult::Done => Ok(()),
        FileChangeResult::Failed { error, .. } => Err(error),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn version_offer(version: &str) -> Option<QuickTuneScript> {
        match offer_for(Some(version)) {
            QuickTuneOffer::Script { script } => Some(script),
            _ => None,
        }
    }

    #[test]
    fn reads_versions() {
        assert_eq!(parse_version("4.7.3"), Some(([4, 7, 3], false)));
        assert_eq!(parse_version("4.8.0-dev"), Some(([4, 8, 0], true)));
        for bad in ["", "4.7", "4.7.3.1", "a.b.c", "4.7.x"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn asks_for_the_script_of_the_same_release() {
        let s = version_offer("4.6.3").unwrap();
        assert_eq!(
            s.url,
            "https://raw.githubusercontent.com/ArduPilot/ardupilot/Copter-4.6.3/libraries/AP_Scripting/applets/VTOL-quicktune.lua"
        );
        assert!(s.known);
        // A newer patch may bring another script.
        assert!(!version_offer("4.7.4").unwrap().known);
        let development = version_offer("4.8.0-dev").unwrap();
        assert_eq!(development.release, "Copter-4.7.3");
        assert!(development.known && development.for_development);
        assert_eq!(version_offer("4.5.8-beta1").unwrap().release, "Copter-4.5.7");
        assert_eq!(offer_for(Some("4.4.4")), QuickTuneOffer::TooOld);
        assert_eq!(offer_for(None), QuickTuneOffer::UnknownFirmware);
    }

    #[test]
    fn takes_only_the_known_content_of_a_known_release() {
        let text = br#"local PARAM_TABLE_PREFIX = "QUIK_" QUIK_RC_FUNC QUIK_ENABLE"#;
        assert!(!is_script(&version_offer("4.7.3").unwrap(), text));
        let newer = version_offer("4.9.0").unwrap();
        assert!(is_script(&newer, text));
        assert!(!is_script(&newer, b"<html>404</html>"));
        assert!(!is_script(&newer, b"\xff\xfe"));
        let mut long = text.to_vec();
        long.resize(MAX_BYTES as usize + 1, b' ');
        assert!(!is_script(&newer, &long));
    }

    #[test]
    fn finds_the_scripts_folder() {
        let dir = |name: &str| gcs_types::VehicleFile {
            name: name.into(),
            path: format!("/{name}"),
            is_dir: true,
            size_bytes: None,
            modified_utc_s: None,
        };
        assert_eq!(scripts_folder(&[dir("LOGS"), dir("APM")]), "/APM/scripts");
        assert_eq!(scripts_folder(&[dir("logs")]), "/scripts");
    }
}
