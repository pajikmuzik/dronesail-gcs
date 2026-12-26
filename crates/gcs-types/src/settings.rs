//! User preferences persisted in the app config directory.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::link::LinkRequest;

/// Current schema version of [`Settings`]. Bump it when a stored field changes
/// meaning, and add a migration in the settings store.
pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

/// Default MAVLink system id of the GCS. ArduPilot's `SYSID_MYGCS` defaults to
/// 255, and only that sysid may send RC overrides or reset the GCS failsafe.
pub const DEFAULT_GCS_SYSTEM_ID: u8 = 255;

/// Which colour theme the UI uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    /// Follow the operating system's light/dark setting.
    #[default]
    System,
    Light,
    Dark,
}

/// Display unit system. Internal values are always SI; this only affects
/// formatting in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum UnitSystem {
    #[default]
    Metric,
    Imperial,
}

/// The map's background layer. Every online source goes through the GCS
/// tile proxy and its disk cache (see ADR 0003 for which sources are allowed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MapLayer {
    /// No imagery: a plain background that needs no network.
    Plain,
    /// The vector map on this computer: a world overview and the areas the
    /// user downloaded (ADR 0019).
    Offline,
    /// OpenStreetMap standard tiles, worldwide (ODbL data; OSM tile usage
    /// policy). Settings saved with the former Czech-only orthophoto layer
    /// load as this.
    #[default]
    #[serde(alias = "cuzk_ortho")]
    Osm,
    /// EOX Sentinel-2 cloudless 2016 (CC BY 4.0), global, about 10 m/px.
    Sentinel2016,
    /// The user's own keyed provider ([`CustomTileSource`]).
    Custom,
}

/// A raster XYZ source the user brings, with their own key in the URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct CustomTileSource {
    pub name: String,
    /// `https://…/{z}/{x}/{y}…`; the key is part of the URL.
    pub url_template: String,
    pub attribution: String,
    pub max_zoom: u8,
    /// Keep tiles on disk. Off by default: many providers forbid it.
    pub cache: bool,
}

/// Default size cap of the map tile cache.
pub const DEFAULT_TILE_CACHE_MB: u32 = 1024;
/// Default takeoff altitude offered in the Live view.
pub const DEFAULT_TAKEOFF_ALT_M: f32 = 10.0;

/// The Live view's customisable parts for one vehicle family. `None` means
/// the built-in default; ids are defined by the UI (`src/features/live`) and
/// unknown ids are ignored, so a newer file still loads in an older app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct LiveLayout {
    /// Telemetry tiles in the right panel, in order.
    pub tiles: Option<Vec<String>>,
    /// Action buttons in the left panel, in order.
    pub actions: Option<Vec<String>>,
    /// Version of the action ids, so the UI can upgrade lists saved by an
    /// older app. `0` (or missing): Arm, the mode list and the E-stop were
    /// fixed controls, not grid items.
    pub actions_version: u32,
}

/// Something in the first-setup guide that only the pilot can judge, and said
/// is right (ADR 0029).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct SetupConfirmation {
    /// The parameter values it was given for. It counts only while the vehicle
    /// still has all of them.
    pub values: BTreeMap<String, f64>,
}

/// A connection the user saved for reuse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct SavedLink {
    pub name: String,
    pub request: LinkRequest,
}

/// The kinds of connection the connection form offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LinkType {
    Serial,
    Udp,
    Tcp,
    /// A simulator on this computer, started by the app or running already.
    Sitl,
}

/// Persisted user preferences.
///
/// `#[serde(default)]` lets older files that miss newer fields load with
/// defaults instead of failing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct Settings {
    /// Schema version the file was written with.
    pub schema_version: u32,
    pub theme: ThemePreference,
    pub units: UnitSystem,
    /// MAVLink system id this GCS uses for its own HEARTBEAT and commands.
    pub gcs_system_id: u8,
    /// Connections saved from the Connect popover.
    pub saved_links: Vec<SavedLink>,
    /// What the pilot connected with last; the connection form starts there.
    pub last_link_type: Option<LinkType>,
    /// Record every session to a `.tlog` file.
    pub tlog_enabled: bool,
    /// Folder for `.tlog` files; `None` means the app's folder in Documents.
    pub tlog_dir: Option<String>,
    /// ArduPilot checkout with a SITL build (`build/sitl/bin`); `None` means
    /// search the usual places.
    pub sitl_ardupilot_dir: Option<String>,
    pub map_layer: MapLayer,
    pub map_custom_source: Option<CustomTileSource>,
    /// PMTiles file that offline areas are cut from; `None` means Protomaps'
    /// newest daily build.
    pub map_areas_url: Option<String>,
    /// Size cap of the map tile cache on disk.
    pub tile_cache_mb: u32,
    /// Last takeoff altitude the pilot used.
    pub takeoff_alt_m: f32,
    /// Live view layouts by vehicle family (`copter`, `plane`, `quad_plane`,
    /// `rover`); a family without an entry uses the defaults.
    pub live_layouts: BTreeMap<String, LiveLayout>,
    /// Parameter names the pilot starred, for every vehicle.
    pub favourite_params: Vec<String>,
    /// The user pressed "I understand" on the safety notice (ADR 0031).
    pub safety_notice_accepted: bool,
    /// Ask GitHub for a new version when the app starts (ADR 0035).
    pub update_check_at_start: bool,
    /// The first-run guide was read or skipped.
    pub first_run_guide_done: bool,
    /// What the pilot confirmed in the first-setup guide: by flight controller
    /// (`VehicleInfo::unique_id`), then by check. Kept on this computer only.
    pub setup_confirmations: BTreeMap<String, BTreeMap<String, SetupConfirmation>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            theme: ThemePreference::default(),
            units: UnitSystem::default(),
            gcs_system_id: DEFAULT_GCS_SYSTEM_ID,
            saved_links: Vec::new(),
            last_link_type: None,
            tlog_enabled: true,
            tlog_dir: None,
            sitl_ardupilot_dir: None,
            map_layer: MapLayer::default(),
            map_custom_source: None,
            map_areas_url: None,
            tile_cache_mb: DEFAULT_TILE_CACHE_MB,
            takeoff_alt_m: DEFAULT_TAKEOFF_ALT_M,
            live_layouts: BTreeMap::new(),
            favourite_params: Vec::new(),
            safety_notice_accepted: false,
            update_check_at_start: true,
            first_run_guide_done: false,
            setup_confirmations: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let parsed: Settings = serde_json::from_str(r#"{ "theme": "dark" }"#).unwrap();
        // Whoever comes from an older version still has to see the notice.
        assert!(!parsed.safety_notice_accepted);
        assert_eq!(parsed.theme, ThemePreference::Dark);
        assert_eq!(parsed.units, UnitSystem::Metric);
        assert_eq!(parsed.gcs_system_id, DEFAULT_GCS_SYSTEM_ID);
        assert!(
            parsed.tlog_enabled,
            "recording is on unless the user turns it off"
        );
        assert!(parsed.saved_links.is_empty());
    }

    #[test]
    fn the_former_orthophoto_layer_loads_as_osm() {
        let parsed: Settings = serde_json::from_str(r#"{ "map_layer": "cuzk_ortho" }"#).unwrap();
        assert_eq!(parsed.map_layer, MapLayer::Osm);
        assert_eq!(Settings::default().map_layer, MapLayer::Osm);
    }

    #[test]
    fn live_layouts_round_trip() {
        let mut settings = Settings::default();
        settings.live_layouts.insert(
            "copter".into(),
            LiveLayout {
                tiles: Some(vec!["altitude".into(), "battery".into()]),
                actions: None,
                actions_version: 1,
            },
        );
        let json = serde_json::to_string(&settings).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, settings);
    }

    #[test]
    fn setup_confirmations_round_trip() {
        let mut settings = Settings::default();
        settings.setup_confirmations.insert(
            "01ab".into(),
            BTreeMap::from([(
                "motors".into(),
                SetupConfirmation {
                    values: BTreeMap::from([("MOT_PWM_TYPE".into(), 6.0)]),
                },
            )]),
        );
        let json = serde_json::to_string(&settings).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, settings);
    }

    #[test]
    fn link_config_uses_a_kind_tag() {
        let json = serde_json::to_string(&crate::LinkConfig::Tcp {
            host: "127.0.0.1".into(),
            port: 5760,
        })
        .unwrap();
        assert_eq!(json, r#"{"kind":"tcp","host":"127.0.0.1","port":5760}"#);
    }

    #[test]
    fn enums_serialize_as_snake_case_strings() {
        let json = serde_json::to_string(&ThemePreference::System).unwrap();
        assert_eq!(json, r#""system""#);
    }
}
