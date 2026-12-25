//! Mission files: Mission Planner's `QGC WPL 110` text (`.waypoints`) and
//! QGroundControl's JSON plan (`.plan`).
//!
//! **`.waypoints`** holds one list, one item per line:
//! `seq current frame command p1 p2 p3 p4 x y z autocontinue`, separated by
//! tabs (spaces are accepted). A mission file starts with the home item.
//! Fence and rally files use the same layout with the `NAV_FENCE_*` and
//! `NAV_RALLY_POINT` commands; a home line in front of them is dropped. Unset
//! params are written as `NaN`, so nothing is lost on a round trip.
//!
//! **`.plan`** (QGC file version 1, mission version 2) holds all three
//! lists. The home position is `plannedHomePosition`; `DO_JUMP` targets are
//! `doJumpId`s, mapped to sequence numbers on import. Survey and other
//! "complex" items are flattened into the simple items QGC stores with them.
//! Fence polygons and circles carry no altitude.

use std::collections::HashMap;
use std::fmt::Write as _;

use gcs_types::{MissionFrame, MissionItem, PlanFile, PlanFileError};
use serde_json::{Value, json};

use crate::missions::has_location;

const WPL_HEADER: &str = "QGC WPL 110";

/// `MAV_CMD` numbers this module needs.
mod cmd {
    pub const NAV_WAYPOINT: u16 = 16;
    pub const DO_JUMP: u16 = 177;
    pub const FENCE_RETURN_POINT: u16 = 5000;
    pub const FENCE_POLYGON_INCLUSION: u16 = 5001;
    pub const FENCE_POLYGON_EXCLUSION: u16 = 5002;
    pub const FENCE_CIRCLE_INCLUSION: u16 = 5003;
    pub const FENCE_CIRCLE_EXCLUSION: u16 = 5004;
    pub const RALLY_POINT: u16 = 5100;
}

/// `MAV_FRAME` numbers in files.
mod frame {
    pub const GLOBAL: u32 = 0;
    pub const MISSION: u32 = 2;
    pub const GLOBAL_RELATIVE_ALT: u32 = 3;
    pub const GLOBAL_INT: u32 = 5;
    pub const GLOBAL_RELATIVE_ALT_INT: u32 = 6;
    pub const GLOBAL_TERRAIN_ALT: u32 = 10;
    pub const GLOBAL_TERRAIN_ALT_INT: u32 = 11;
}

/// `MAV_AUTOPILOT_ARDUPILOTMEGA`, the `.plan` firmware type.
const FIRMWARE_ARDUPILOT: u32 = 3;
/// `.plan` defaults QGC needs; DroneSail GCS does not use them.
const DEFAULT_CRUISE_SPEED_MPS: f64 = 15.0;
const DEFAULT_HOVER_SPEED_MPS: f64 = 5.0;
/// QGC `AltitudeMode`: relative, AMSL, terrain ("calculated above terrain"
/// is 2 and is not written).
const QGC_ALT_RELATIVE: u32 = 1;
const QGC_ALT_AMSL: u32 = 2;
const QGC_ALT_TERRAIN: u32 = 3;

fn is_fence(command: u16) -> bool {
    (cmd::FENCE_RETURN_POINT..=cmd::FENCE_CIRCLE_EXCLUSION).contains(&command)
}

fn frame_from_number(n: u32) -> Result<MissionFrame, PlanFileError> {
    Ok(match n {
        frame::GLOBAL | frame::GLOBAL_INT => MissionFrame::Amsl,
        frame::GLOBAL_RELATIVE_ALT | frame::GLOBAL_RELATIVE_ALT_INT => MissionFrame::Relative,
        frame::GLOBAL_TERRAIN_ALT | frame::GLOBAL_TERRAIN_ALT_INT => MissionFrame::Terrain,
        frame::MISSION => MissionFrame::Mission,
        other => return Err(PlanFileError::UnsupportedFrame { frame: other }),
    })
}

fn frame_number(f: MissionFrame) -> u32 {
    match f {
        MissionFrame::Amsl => frame::GLOBAL,
        MissionFrame::Relative => frame::GLOBAL_RELATIVE_ALT,
        MissionFrame::Terrain => frame::GLOBAL_TERRAIN_ALT,
        MissionFrame::Mission => frame::MISSION,
    }
}

/// Items without a position keep params 5–7 as plain numbers, whatever
/// frame the file gave them (Mission Planner writes 0 or 3).
fn normalise(mut item: MissionItem) -> MissionItem {
    if !has_location(item.command) {
        item.frame = MissionFrame::Mission;
    }
    item
}

fn param(v: f32) -> Option<f32> {
    (!v.is_nan()).then_some(v)
}

/// Reads a mission file of either format.
pub fn parse(text: &str) -> Result<PlanFile, PlanFileError> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with(WPL_HEADER) {
        parse_waypoints(trimmed)
    } else if trimmed.starts_with('{') {
        parse_plan(trimmed)
    } else {
        Err(PlanFileError::UnknownFormat)
    }
}

// ---- .waypoints -------------------------------------------------------------

fn parse_waypoints(text: &str) -> Result<PlanFile, PlanFileError> {
    let mut items = Vec::new();
    for (index, line) in text.lines().enumerate().skip(1) {
        let line_no = index as u32 + 1;
        let bad = || PlanFileError::BadLine { line: line_no };
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.is_empty() {
            continue;
        }
        if fields.len() != 12 {
            return Err(bad());
        }
        let int = |i: usize| fields[i].parse::<u32>().map_err(|_| bad());
        let float = |i: usize| fields[i].parse::<f64>().map_err(|_| bad());
        let command = u16::try_from(int(3)?).map_err(|_| bad())?;
        let item = MissionItem {
            command,
            frame: frame_from_number(int(2)?)?,
            param1: param(float(4)? as f32),
            param2: param(float(5)? as f32),
            param3: param(float(6)? as f32),
            param4: param(float(7)? as f32),
            lat_deg: float(8)?,
            lon_deg: float(9)?,
            alt_m: float(10)? as f32,
            autocontinue: int(11)? != 0,
        };
        items.push(normalise(item));
    }

    let fence = items.iter().any(|i| is_fence(i.command));
    let rally = items.iter().any(|i| i.command == cmd::RALLY_POINT);
    if !fence && !rally {
        return Ok(PlanFile {
            mission: Some(items),
            ..PlanFile::default()
        });
    }
    // Mission Planner may put a home line in front of fence and rally points.
    if items.first().is_some_and(|i| i.command == cmd::NAV_WAYPOINT) {
        items.remove(0);
    }
    let pure_fence = items.iter().all(|i| is_fence(i.command));
    let pure_rally = items.iter().all(|i| i.command == cmd::RALLY_POINT);
    match (pure_fence, pure_rally) {
        (true, _) => Ok(PlanFile {
            fence: Some(items),
            ..PlanFile::default()
        }),
        (_, true) => Ok(PlanFile {
            rally: Some(items),
            ..PlanFile::default()
        }),
        _ => Err(PlanFileError::MixedTypes),
    }
}

/// Writes one list as `QGC WPL 110`. A mission list starts with home.
pub fn write_waypoints(items: &[MissionItem]) -> String {
    let mut out = String::from(WPL_HEADER);
    out.push_str("\r\n");
    let num = |v: Option<f32>| v.map_or_else(|| "NaN".to_owned(), |v| v.to_string());
    for (seq, i) in items.iter().enumerate() {
        let current = u8::from(seq == 0);
        // Writing to a String cannot fail.
        let _ = write!(
            out,
            "{seq}\t{current}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\r\n",
            frame_number(i.frame),
            i.command,
            num(i.param1),
            num(i.param2),
            num(i.param3),
            num(i.param4),
            i.lat_deg,
            i.lon_deg,
            i.alt_m,
            u8::from(i.autocontinue),
        );
    }
    out
}

// ---- .plan ------------------------------------------------------------------

fn bad_json(message: impl Into<String>) -> PlanFileError {
    PlanFileError::BadJson {
        message: message.into(),
    }
}

fn number(v: &Value, what: &str) -> Result<f64, PlanFileError> {
    v.as_f64()
        .ok_or_else(|| bad_json(format!("{what} is not a number")))
}

/// `[lat, lon]` or `[lat, lon, alt]`.
fn coordinate(v: &Value, what: &str) -> Result<(f64, f64, f64), PlanFileError> {
    let a = v
        .as_array()
        .filter(|a| a.len() >= 2)
        .ok_or_else(|| bad_json(format!("{what} is not a coordinate")))?;
    let alt = a.get(2).map(|v| number(v, what)).transpose()?.unwrap_or(0.0);
    Ok((number(&a[0], what)?, number(&a[1], what)?, alt))
}

fn positioned(
    command: u16,
    frame: MissionFrame,
    params: [Option<f32>; 4],
    at: (f64, f64, f64),
) -> MissionItem {
    let [param1, param2, param3, param4] = params;
    MissionItem {
        command,
        frame,
        param1,
        param2,
        param3,
        param4,
        lat_deg: at.0,
        lon_deg: at.1,
        alt_m: at.2 as f32,
        autocontinue: true,
    }
}

/// A `SimpleItem`, with its `doJumpId`.
fn simple_item(v: &Value) -> Result<(MissionItem, Option<u64>), PlanFileError> {
    let command = v["command"]
        .as_u64()
        .and_then(|c| u16::try_from(c).ok())
        .ok_or_else(|| bad_json("an item has no command"))?;
    let frame_no = v["frame"]
        .as_u64()
        .and_then(|f| u32::try_from(f).ok())
        .ok_or_else(|| bad_json("an item has no frame"))?;
    let params = v["params"]
        .as_array()
        .filter(|p| p.len() == 7)
        .ok_or_else(|| bad_json("an item does not have 7 params"))?;
    // QGC writes NaN as null.
    let p = |i: usize| params[i].as_f64();
    let item = MissionItem {
        command,
        frame: frame_from_number(frame_no)?,
        param1: p(0).map(|v| v as f32),
        param2: p(1).map(|v| v as f32),
        param3: p(2).map(|v| v as f32),
        param4: p(3).map(|v| v as f32),
        lat_deg: p(4).unwrap_or(0.0),
        lon_deg: p(5).unwrap_or(0.0),
        alt_m: p(6).unwrap_or(0.0) as f32,
        autocontinue: v["autoContinue"].as_bool().unwrap_or(true),
    };
    Ok((normalise(item), v["doJumpId"].as_u64()))
}

fn mission_items(mission: &Value) -> Result<Vec<MissionItem>, PlanFileError> {
    let home = coordinate(&mission["plannedHomePosition"], "plannedHomePosition")?;
    let mut items = vec![positioned(
        cmd::NAV_WAYPOINT,
        MissionFrame::Amsl,
        [Some(0.0); 4],
        home,
    )];
    let mut jump_ids: HashMap<u64, usize> = HashMap::new();
    let mut add = |(item, jump_id): (MissionItem, Option<u64>), items: &mut Vec<MissionItem>| {
        if let Some(id) = jump_id {
            jump_ids.insert(id, items.len());
        }
        items.push(item);
    };
    let list = mission["items"]
        .as_array()
        .ok_or_else(|| bad_json("the mission has no items"))?;
    for v in list {
        match v["type"].as_str() {
            Some("SimpleItem") => add(simple_item(v)?, &mut items),
            Some("ComplexItem") => {
                // Surveys and scans keep the items QGC generated.
                let generated = v["TransectStyleComplexItem"]["Items"].as_array().ok_or_else(|| {
                    let kind = v["complexItemType"].as_str().unwrap_or("unknown");
                    bad_json(format!("the complex item \"{kind}\" is not supported"))
                })?;
                for g in generated {
                    add(simple_item(g)?, &mut items);
                }
            }
            _ => return Err(bad_json("an item has an unknown type")),
        }
    }
    for item in &mut items {
        if item.command == cmd::DO_JUMP
            && let Some(seq) = item.param1.and_then(|id| jump_ids.get(&(id as u64)))
        {
            item.param1 = Some(*seq as f32);
        }
    }
    Ok(items)
}

fn fence_items(fence: &Value) -> Result<Vec<MissionItem>, PlanFileError> {
    let mut items = Vec::new();
    if fence.get("breachReturn").is_some_and(|v| !v.is_null()) {
        let at = coordinate(&fence["breachReturn"], "breachReturn")?;
        items.push(positioned(
            cmd::FENCE_RETURN_POINT,
            MissionFrame::Relative,
            [Some(0.0); 4],
            at,
        ));
    }
    for polygon in fence["polygons"].as_array().into_iter().flatten() {
        let inclusion = polygon["inclusion"].as_bool().unwrap_or(true);
        let command = if inclusion {
            cmd::FENCE_POLYGON_INCLUSION
        } else {
            cmd::FENCE_POLYGON_EXCLUSION
        };
        let vertices = polygon["polygon"]
            .as_array()
            .ok_or_else(|| bad_json("a fence polygon has no vertices"))?;
        let count = vertices.len() as f32;
        for vertex in vertices {
            let (lat, lon, _) = coordinate(vertex, "a fence vertex")?;
            items.push(positioned(
                command,
                MissionFrame::Amsl,
                [Some(count), Some(0.0), Some(0.0), Some(0.0)],
                (lat, lon, 0.0),
            ));
        }
    }
    for circle in fence["circles"].as_array().into_iter().flatten() {
        let inclusion = circle["inclusion"].as_bool().unwrap_or(true);
        let command = if inclusion {
            cmd::FENCE_CIRCLE_INCLUSION
        } else {
            cmd::FENCE_CIRCLE_EXCLUSION
        };
        let (lat, lon, _) = coordinate(&circle["circle"]["center"], "a fence circle centre")?;
        let radius = number(&circle["circle"]["radius"], "a fence circle radius")? as f32;
        items.push(positioned(
            command,
            MissionFrame::Amsl,
            [Some(radius), Some(0.0), Some(0.0), Some(0.0)],
            (lat, lon, 0.0),
        ));
    }
    Ok(items)
}

fn rally_items(rally: &Value) -> Result<Vec<MissionItem>, PlanFileError> {
    rally["points"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let at = coordinate(p, "a rally point")?;
            Ok(positioned(
                cmd::RALLY_POINT,
                MissionFrame::Relative,
                [Some(0.0); 4],
                at,
            ))
        })
        .collect()
}

fn parse_plan(text: &str) -> Result<PlanFile, PlanFileError> {
    let root: Value = serde_json::from_str(text).map_err(|e| bad_json(e.to_string()))?;
    if root["fileType"].as_str() != Some("Plan") {
        return Err(PlanFileError::UnknownFormat);
    }
    let present = |key: &str| root.get(key).is_some_and(|v| v.is_object());
    Ok(PlanFile {
        mission: present("mission")
            .then(|| mission_items(&root["mission"]))
            .transpose()?,
        fence: present("geoFence")
            .then(|| fence_items(&root["geoFence"]))
            .transpose()?,
        rally: present("rallyPoints")
            .then(|| rally_items(&root["rallyPoints"]))
            .transpose()?,
    })
}

/// An `f32` as the shortest decimal that reads back to it (30.4, not
/// 30.399999618530273).
fn json_f32(v: f32) -> Value {
    v.to_string().parse::<f64>().map_or(Value::Null, |v| json!(v))
}

fn json_param(v: Option<f32>) -> Value {
    v.map_or(Value::Null, json_f32)
}

fn qgc_altitude_mode(frame: MissionFrame) -> Value {
    match frame {
        MissionFrame::Relative => json!(QGC_ALT_RELATIVE),
        MissionFrame::Amsl => json!(QGC_ALT_AMSL),
        MissionFrame::Terrain => json!(QGC_ALT_TERRAIN),
        MissionFrame::Mission => Value::Null,
    }
}

fn plan_mission(items: &[MissionItem]) -> Value {
    let home = items.first();
    let planned_home = home.map_or(json!([0.0, 0.0, 0.0]), |h| {
        json!([h.lat_deg, h.lon_deg, json_f32(h.alt_m)])
    });
    // doJumpId = sequence number, so DO_JUMP targets need no change.
    let list: Vec<Value> = items
        .iter()
        .enumerate()
        .skip(1)
        .map(|(seq, i)| {
            let mut item = json!({
                "type": "SimpleItem",
                "autoContinue": i.autocontinue,
                "command": i.command,
                "doJumpId": seq,
                "frame": frame_number(i.frame),
                "params": [
                    json_param(i.param1),
                    json_param(i.param2),
                    json_param(i.param3),
                    json_param(i.param4),
                    i.lat_deg,
                    i.lon_deg,
                    json_f32(i.alt_m),
                ],
            });
            if i.frame != MissionFrame::Mission {
                item["Altitude"] = json_f32(i.alt_m);
                item["AltitudeMode"] = qgc_altitude_mode(i.frame);
                item["AMSLAltAboveTerrain"] = Value::Null;
            }
            item
        })
        .collect();
    json!({
        "version": 2,
        "firmwareType": FIRMWARE_ARDUPILOT,
        "vehicleType": 0,
        "cruiseSpeed": DEFAULT_CRUISE_SPEED_MPS,
        "hoverSpeed": DEFAULT_HOVER_SPEED_MPS,
        "plannedHomePosition": planned_home,
        "items": list,
    })
}

fn plan_fence(items: &[MissionItem]) -> Value {
    let mut polygons = Vec::new();
    let mut circles = Vec::new();
    let mut breach_return = Value::Null;
    let mut i = 0;
    while i < items.len() {
        let item = &items[i];
        match item.command {
            cmd::FENCE_POLYGON_INCLUSION | cmd::FENCE_POLYGON_EXCLUSION => {
                // A polygon is the run of vertices param 1 announces.
                let count = item.param1.map_or(1, |c| c.max(1.0) as usize);
                let vertices: Vec<Value> = items[i..]
                    .iter()
                    .take(count)
                    .take_while(|v| v.command == item.command)
                    .map(|v| json!([v.lat_deg, v.lon_deg]))
                    .collect();
                i += vertices.len();
                polygons.push(json!({
                    "inclusion": item.command == cmd::FENCE_POLYGON_INCLUSION,
                    "polygon": vertices,
                    "version": 1,
                }));
                continue;
            }
            cmd::FENCE_CIRCLE_INCLUSION | cmd::FENCE_CIRCLE_EXCLUSION => circles.push(json!({
                "inclusion": item.command == cmd::FENCE_CIRCLE_INCLUSION,
                "circle": { "center": [item.lat_deg, item.lon_deg], "radius": json_f32(item.param1.unwrap_or(0.0)) },
                "version": 1,
            })),
            cmd::FENCE_RETURN_POINT => breach_return = json!([item.lat_deg, item.lon_deg, json_f32(item.alt_m)]),
            _ => {}
        }
        i += 1;
    }
    let mut fence = json!({ "version": 2, "polygons": polygons, "circles": circles });
    if !breach_return.is_null() {
        fence["breachReturn"] = breach_return;
    }
    fence
}

fn plan_rally(items: &[MissionItem]) -> Value {
    let points: Vec<Value> = items
        .iter()
        .map(|p| json!([p.lat_deg, p.lon_deg, json_f32(p.alt_m)]))
        .collect();
    json!({ "version": 2, "points": points })
}

/// Writes a QGC `.plan`. Lists that are `None` are written empty, as QGC
/// expects all three sections.
pub fn write_plan(plan: &PlanFile) -> String {
    let root = json!({
        "fileType": "Plan",
        "version": 1,
        "groundStation": "DroneSail GCS",
        "mission": plan_mission(plan.mission.as_deref().unwrap_or_default()),
        "geoFence": plan_fence(plan.fence.as_deref().unwrap_or_default()),
        "rallyPoints": plan_rally(plan.rally.as_deref().unwrap_or_default()),
    });
    // Serialising a Value cannot fail.
    serde_json::to_string_pretty(&root).unwrap_or_default()
}

#[cfg(test)]
mod tests;
