//! ArduPilot's firmware list, `manifest.json.gz` on firmware.ardupilot.org
//! (`Tools/scripts/generate_manifest.py`).
//!
//! It names every file ever released: about 110 000 entries, 90 MB of JSON.
//! [`read`] keeps the `.apj` files for vehicles while it reads and drops the
//! rest, so the whole list is never in memory.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::io::Read;

use gcs_types::{FirmwareBoard, FirmwareChannel, FirmwareRelease, FirmwareVehicle, UsbId};
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

/// Where the list and every firmware file come from. A release elsewhere is
/// left out of the list, so nothing is ever downloaded from another server.
pub const SERVER: &str = "https://firmware.ardupilot.org/";
pub const MANIFEST_URL: &str = "https://firmware.ardupilot.org/manifest.json.gz";
/// Characters of a commit id that name a release; `.apj` files carry as many.
const SHA_LEN: usize = 8;

/// The firmware a pilot can choose from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    /// By name.
    pub boards: Vec<FirmwareBoard>,
    releases: Vec<FirmwareRelease>,
}

impl Catalog {
    /// The releases for a board: by vehicle, then stable, beta, dev and older
    /// stable releases, the newest first.
    pub fn releases(&self, platform: &str) -> Vec<FirmwareRelease> {
        self.releases
            .iter()
            .filter(|r| r.platform == platform)
            .cloned()
            .collect()
    }

    pub fn release(&self, path: &str) -> Option<&FirmwareRelease> {
        self.releases.iter().find(|r| r.path == path)
    }

    fn new(entries: Vec<Entry>) -> Self {
        let mut boards: BTreeMap<String, FirmwareBoard> = BTreeMap::new();
        let mut releases = Vec::with_capacity(entries.len());
        for entry in entries {
            let Some(release) = entry.release() else { continue };
            let board = boards
                .entry(release.platform.clone())
                .or_insert_with(|| FirmwareBoard {
                    platform: release.platform.clone(),
                    board_id: release.board_id,
                    brand: None,
                    manufacturer: None,
                    usb_ids: Vec::new(),
                    bootloader_names: Vec::new(),
                    vehicles: Vec::new(),
                });
            board.brand = board.brand.take().or(entry.brand_name);
            board.manufacturer = board.manufacturer.take().or(entry.manufacturer);
            add_new(&mut board.usb_ids, entry.usb.iter().filter_map(|id| usb_id(id)));
            add_new(&mut board.bootloader_names, entry.bootloader_str);
            add_new(&mut board.vehicles, [release.vehicle]);
            releases.push(release);
        }
        for board in boards.values_mut() {
            board.vehicles.sort_unstable();
        }
        // The current stable release is listed twice: as stable, and by number.
        let stable: HashSet<_> = releases
            .iter()
            .filter(|r| r.channel == FirmwareChannel::Stable)
            .map(|r| (r.platform.clone(), r.vehicle, r.version.clone()))
            .collect();
        releases.retain(|r| {
            r.channel != FirmwareChannel::OlderStable
                || !stable.contains(&(r.platform.clone(), r.vehicle, r.version.clone()))
        });
        releases.sort_by(|a, b| {
            (&a.platform, a.vehicle, a.channel)
                .cmp(&(&b.platform, b.vehicle, b.channel))
                .then_with(|| numbers(&b.version).cmp(&numbers(&a.version)))
        });
        Self {
            boards: boards.into_values().collect(),
            releases,
        }
    }
}

fn add_new<T: PartialEq>(list: &mut Vec<T>, more: impl IntoIterator<Item = T>) {
    for item in more {
        if !list.contains(&item) {
            list.push(item);
        }
    }
}

/// `4.7.4-beta1` → [4, 7, 4, 1], to sort by.
fn numbers(version: &str) -> Vec<u32> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// `0x2dae/0x1058`.
fn usb_id(text: &str) -> Option<UsbId> {
    let hex = |part: &str| {
        let part = part.trim().to_ascii_lowercase();
        u16::from_str_radix(part.strip_prefix("0x")?, 16).ok()
    };
    let (vid, pid) = text.split_once('/')?;
    Some(UsbId {
        vid: hex(vid)?,
        pid: hex(pid)?,
    })
}

/// Reads the unpacked list.
pub fn read(json: impl Read) -> Result<Catalog, serde_json::Error> {
    let mut json = serde_json::Deserializer::from_reader(std::io::BufReader::new(json));
    let entries = Manifest.deserialize(&mut json)?;
    json.end()?;
    Ok(Catalog::new(entries))
}

/// The parts of an entry that matter. All optional: what an `.elf` lacks must
/// not make the list unreadable.
#[derive(Debug, Deserialize)]
struct Entry {
    #[serde(default)]
    format: String,
    #[serde(default)]
    vehicletype: String,
    #[serde(default, rename = "mav-type")]
    mav_type: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    url: String,
    #[serde(default, rename = "git-sha")]
    git_sha: String,
    #[serde(default, rename = "mav-firmware-version-type")]
    version_type: String,
    #[serde(default, rename = "mav-firmware-version-str")]
    version_str: String,
    board_id: Option<u32>,
    image_size: Option<u32>,
    #[serde(default, rename = "USBID")]
    usb: Vec<String>,
    #[serde(default)]
    bootloader_str: Vec<String>,
    brand_name: Option<String>,
    manufacturer: Option<String>,
}

impl Entry {
    fn vehicle(&self) -> Option<FirmwareVehicle> {
        Some(match self.vehicletype.as_str() {
            "Copter" if self.mav_type == "HELICOPTER" => FirmwareVehicle::Helicopter,
            "Copter" => FirmwareVehicle::Copter,
            "Plane" => FirmwareVehicle::Plane,
            "Rover" => FirmwareVehicle::Rover,
            "Sub" => FirmwareVehicle::Sub,
            "AntennaTracker" => FirmwareVehicle::AntennaTracker,
            "Blimp" => FirmwareVehicle::Blimp,
            // AP_Periph is for CAN nodes, not for flight controllers.
            _ => return None,
        })
    }

    fn release(&self) -> Option<FirmwareRelease> {
        /// `mav-firmware-version-type` of a numbered stable release.
        const NUMBERED: &str = "STABLE-";
        let channel = match self.version_type.as_str() {
            "OFFICIAL" => FirmwareChannel::Stable,
            "BETA" => FirmwareChannel::Beta,
            "DEV" => FirmwareChannel::Dev,
            t if t.starts_with(NUMBERED) => FirmwareChannel::OlderStable,
            _ => return None,
        };
        // Some old releases carry the wrong number in the text field.
        let version = match self.version_type.strip_prefix(NUMBERED) {
            Some(number) => number,
            None => self.version_str.trim_start_matches(['V', 'v']),
        };
        if version.is_empty() || self.platform.is_empty() || self.git_sha.len() < SHA_LEN {
            return None;
        }
        Some(FirmwareRelease {
            path: self.url.strip_prefix(SERVER)?.to_owned(),
            platform: self.platform.clone(),
            board_id: self.board_id?,
            vehicle: self.vehicle()?,
            channel,
            version: version.to_owned(),
            git_sha: self.git_sha.get(..SHA_LEN)?.to_owned(),
            image_bytes: self.image_size?,
        })
    }

    fn wanted(&self) -> bool {
        self.format == "apj" && self.vehicle().is_some()
    }
}

/// The whole file: `{"format-version": …, "firmware": [ … ]}`.
struct Manifest;

impl<'de> DeserializeSeed<'de> for Manifest {
    type Value = Vec<Entry>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Manifest {
    type Value = Vec<Entry>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ArduPilot's firmware list")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut entries = None;
        while let Some(key) = map.next_key::<String>()? {
            if key == "firmware" {
                entries = Some(map.next_value_seed(Entries)?);
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        entries.ok_or_else(|| serde::de::Error::missing_field("firmware"))
    }
}

/// The entries, filtered one by one.
struct Entries;

impl<'de> DeserializeSeed<'de> for Entries {
    type Value = Vec<Entry>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Entries {
    type Value = Vec<Entry>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of firmware files")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut kept = Vec::new();
        while let Some(entry) = seq.next_element::<Entry>()? {
            if entry.wanted() {
                kept.push(entry);
            }
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn entry(vehicle: &str, platform: &str, kind: &str, version: &str) -> Value {
        json!({
            "format": "apj", "vehicletype": vehicle, "platform": platform, "mav-type": vehicle,
            "mav-firmware-version-type": kind, "mav-firmware-version-str": version, "latest": 0,
            "git-sha": "d9c5097c3d8333435712ffed86bca8ce00c4bb46", "board_id": 140, "image_size": 1000,
            "url": format!("{SERVER}{vehicle}/{kind}/{platform}/ardu.apj"),
            "USBID": ["0x2dae/0x1016"], "bootloader_str": [format!("{platform}-BL")],
        })
    }

    fn catalog(entries: Vec<Value>) -> Catalog {
        let text = json!({"format-version": "1.0.0", "firmware": entries, "extra": {"a": [1]}}).to_string();
        read(text.as_bytes()).unwrap()
    }

    #[test]
    fn sorts_releases_and_drops_the_double_stable_one() {
        let c = catalog(vec![
            entry("Copter", "CubeOrange", "STABLE-4.6.3", "V4.6.3"),
            entry("Copter", "CubeOrange", "STABLE-4.7.3", "V4.7.3"),
            entry("Copter", "CubeOrange", "DEV", "V4.8.0-dev"),
            entry("Copter", "CubeOrange", "STABLE-4.6.10", "V3.5.0"),
            entry("Copter", "CubeOrange", "BETA", "V4.7.4-beta1"),
            entry("Copter", "CubeOrange", "OFFICIAL", "V4.7.3"),
            entry("Copter", "Other", "OFFICIAL", "V4.7.3"),
        ]);
        let found = c.releases("CubeOrange");
        let list: Vec<_> = found.iter().map(|r| (r.channel, r.version.as_str())).collect();
        assert_eq!(
            list,
            [
                (FirmwareChannel::Stable, "4.7.3"),
                (FirmwareChannel::Beta, "4.7.4-beta1"),
                (FirmwareChannel::Dev, "4.8.0-dev"),
                (FirmwareChannel::OlderStable, "4.6.10"),
                (FirmwareChannel::OlderStable, "4.6.3"),
            ]
        );
        assert_eq!(found[0].git_sha, "d9c5097c");
        assert_eq!(c.release(&found[0].path), Some(&found[0]));
        assert_eq!(c.release("Copter/stable/none.apj"), None);
    }

    #[test]
    fn gathers_what_is_known_of_a_board() {
        let mut heli = entry("Copter", "CubeOrange", "OFFICIAL", "V4.7.3");
        heli["mav-type"] = "HELICOPTER".into();
        heli["USBID"] = json!(["0x2DAE/0x1016", "0x26AC/0x0011", "nonsense"]);
        heli["brand_name"] = "Cube Orange".into();
        let c = catalog(vec![
            heli,
            entry("Plane", "CubeOrange", "OFFICIAL", "V4.7.3"),
            entry("Copter", "CubeOrange", "BETA", "V4.7.4-beta1"),
        ]);
        assert_eq!(c.boards.len(), 1);
        let board = &c.boards[0];
        assert_eq!(board.brand.as_deref(), Some("Cube Orange"));
        assert_eq!(
            board.vehicles,
            [
                FirmwareVehicle::Copter,
                FirmwareVehicle::Helicopter,
                FirmwareVehicle::Plane
            ]
        );
        let ids: Vec<_> = board.usb_ids.iter().map(|u| (u.vid, u.pid)).collect();
        assert_eq!(ids, [(0x2DAE, 0x1016), (0x26AC, 0x0011)]);
        assert_eq!(board.bootloader_names, ["CubeOrange-BL"]);
    }

    #[test]
    fn leaves_out_what_cannot_be_flashed_here() {
        let mut hex = entry("Copter", "CubeOrange", "OFFICIAL", "V4.7.3");
        hex["format"] = "hex".into();
        let mut elsewhere = entry("Copter", "CubeOrange", "OFFICIAL", "V4.7.3");
        elsewhere["url"] = "https://example.com/arducopter.apj".into();
        let mut no_id = entry("Copter", "CubeOrange", "OFFICIAL", "V4.7.3");
        no_id.as_object_mut().unwrap().remove("board_id");
        let periph = entry("AP_Periph", "f303-GPS", "OFFICIAL", "V1.7.0");
        assert_eq!(
            catalog(vec![hex, elsewhere, no_id, periph, json!({"format": "elf"})]),
            Catalog::default()
        );
    }

    #[test]
    fn refuses_what_is_not_the_list() {
        for text in [
            "",
            "[]",
            "{}",
            r#"{"firmware": 3}"#,
            r#"{"firmware": [{"format": "apj""#,
        ] {
            assert!(read(text.as_bytes()).is_err(), "{text}");
        }
    }
}
