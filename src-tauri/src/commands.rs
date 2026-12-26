//! Tauri commands exposed to the UI. Each one is also registered with
//! tauri-specta, which generates a typed wrapper in `src/bindings/`.

use gcs_core::missions::MissionOp;
use gcs_core::params::ParamOp;
use gcs_types::{
    ActionRequest, ActionResult, ActionUnavailable, AttitudeSample, FlightMode, GcsSnapshot,
    InspectorSnapshot, LinkConfig, LinkId, LinkRequest, MessageKey, MissionItem, MissionResult, MissionType,
    OutputConfig, ParamResult, SerialPortInfo, Settings, SitlInstanceInfo, SitlStartRequest, SitlStatus,
    StatusMessage, StreamGroup, VehicleAction, VehicleClass,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tokio::sync::broadcast::error::RecvError;

use crate::error::AppError;
use crate::firmware::Firmware;
use crate::gcs::{self, Gcs};
use crate::in_front::in_front;
use crate::maps::Maps;
use crate::settings::SettingsStore;
use crate::sitl::{self, Sitl};
use crate::tiles::{TileCacheInfo, Tiles};

/// Returns the current user settings.
#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> Settings {
    store.get()
}

/// Saves new user settings, applies them to the core, and returns what was stored.
#[tauri::command]
pub fn set_settings(
    app: AppHandle,
    store: State<'_, SettingsStore>,
    gcs: State<'_, Gcs>,
    sitl: State<'_, Sitl>,
    tiles: State<'_, Tiles>,
    maps: State<'_, Maps>,
    settings: Settings,
) -> Result<Settings, AppError> {
    let saved = store.set(settings)?;
    gcs::apply(&app, &gcs, &saved)?;
    sitl.set_dir(sitl::locate(&app, &saved));
    tiles.apply(&saved);
    maps.apply(&saved);
    Ok(saved)
}

/// Lists serial ports, likely flight controllers and radios first.
#[tauri::command]
pub async fn list_serial_ports() -> Result<Vec<SerialPortInfo>, AppError> {
    // Enumeration can block for a moment (USB descriptors), so keep it off
    // the async workers.
    tokio::task::spawn_blocking(gcs_proto::transport::list_serial_ports)
        .await
        .map_err(|err| AppError::Io(err.to_string()))?
        .map_err(AppError::from)
}

/// Opens a vehicle link. It reconnects by itself until closed.
#[tauri::command]
pub fn open_link(
    gcs: State<'_, Gcs>,
    firmware: State<'_, Firmware>,
    request: LinkRequest,
) -> Result<LinkId, AppError> {
    // It could take the port of the board that is being flashed.
    if matches!(request.config, LinkConfig::Serial { .. }) && firmware.is_flashing() {
        return Err(AppError::Flashing(
            "A board is being flashed. Connect when that is done.".to_owned(),
        ));
    }
    tracing::info!(?request, "open link");
    Ok(gcs.0.open_link(request)?)
}

/// Closes a vehicle link, and stops the simulator behind it if the GCS started one.
#[tauri::command]
pub fn close_link(gcs: State<'_, Gcs>, sitl: State<'_, Sitl>, id: LinkId) -> Result<(), AppError> {
    tracing::info!(id, "close link");
    gcs.0.close(id)?;
    sitl.stop_for_link(id);
    Ok(())
}

/// Starts an ArduPilot SITL simulator on this computer and connects to it.
#[tauri::command]
pub async fn start_sitl(
    gcs: State<'_, Gcs>,
    sitl: State<'_, Sitl>,
    request: SitlStartRequest,
) -> Result<SitlInstanceInfo, AppError> {
    tracing::info!(?request, "start SITL");
    sitl.start(&gcs, request).await
}

/// Streams [`SitlStatus`] (ArduPilot build found, running simulators) to the
/// UI, starting with the current one.
#[tauri::command]
pub fn subscribe_sitl(sitl: State<'_, Sitl>, on_status: Channel<SitlStatus>) {
    let mut status = sitl.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let current = status.borrow_and_update().clone();
            if on_status.send(current).is_err() || status.changed().await.is_err() {
                break;
            }
        }
    });
}

/// Starts forwarding all vehicle traffic to another tool (opt-in).
#[tauri::command]
pub fn add_output(gcs: State<'_, Gcs>, config: OutputConfig) -> Result<LinkId, AppError> {
    tracing::info!(?config, "add forwarding output");
    Ok(gcs.0.add_output(config)?)
}

/// Stops a forwarding output.
#[tauri::command]
pub fn remove_output(gcs: State<'_, Gcs>, id: LinkId) -> Result<(), AppError> {
    tracing::info!(id, "remove forwarding output");
    Ok(gcs.0.close(id)?)
}

/// Streams [`GcsSnapshot`]s (links, vehicles, outputs, warnings) to the UI,
/// at most 4 per second, starting with the current one. The stream ends when
/// the UI drops the channel.
#[tauri::command]
pub fn subscribe_gcs(gcs: State<'_, Gcs>, on_snapshot: Channel<GcsSnapshot>) {
    let mut snapshots = gcs.0.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let snapshot = snapshots.borrow_and_update().clone();
            if on_snapshot.send(snapshot).is_err() {
                break; // the window went away
            }
            if snapshots.changed().await.is_err() {
                break; // the core stopped
            }
        }
    });
}

/// Asks a vehicle to do something (arm, change mode, take off, fly to a
/// point, …) and returns once every command it takes was answered, refused or
/// timed out.
#[tauri::command]
pub async fn vehicle_action(
    window: tauri::WebviewWindow,
    gcs: State<'_, Gcs>,
    request: ActionRequest,
) -> Result<ActionResult, AppError> {
    tracing::info!(?request, "vehicle action");
    // A held test needs a renewal every second, so this check also ends one
    // when the system never reported that the window lost the front (ADR 0033).
    let spins = matches!(
        request.action,
        VehicleAction::MotorTestHold { .. } | VehicleAction::MotorTestUpdate { .. }
    );
    if spins && !in_front(&window) {
        gcs.0.stop_motor_tests()?;
        return Ok(ActionResult::Unavailable {
            reason: ActionUnavailable::NotInFront,
        });
    }
    // A board in its bootloader stays there: only a flash, which starts it
    // again, may send it there.
    if matches!(request.action, VehicleAction::RebootToBootloader { .. }) {
        return Ok(ActionResult::Unavailable {
            reason: ActionUnavailable::NotSupported,
        });
    }
    let result = gcs.0.vehicle_action(request.system_id, request.action).await?;
    tracing::info!(?result, "vehicle action result");
    Ok(result)
}

/// Reads the mission, fence or rally list from a vehicle.
#[tauri::command]
pub async fn mission_download(
    gcs: State<'_, Gcs>,
    system_id: u8,
    mission_type: MissionType,
) -> Result<MissionResult, AppError> {
    tracing::info!(system_id, ?mission_type, "mission download");
    Ok(gcs
        .0
        .mission(system_id, MissionOp::Download(mission_type))
        .await?)
}

/// Writes a mission, fence or rally list to a vehicle, then reads it back
/// and compares. A mission list starts with the home item.
#[tauri::command]
pub async fn mission_upload(
    gcs: State<'_, Gcs>,
    system_id: u8,
    mission_type: MissionType,
    items: Vec<MissionItem>,
) -> Result<MissionResult, AppError> {
    tracing::info!(system_id, ?mission_type, items = items.len(), "mission upload");
    Ok(gcs
        .0
        .mission(system_id, MissionOp::Upload(mission_type, items))
        .await?)
}

/// Stops the transfer running with a vehicle.
#[tauri::command]
pub fn mission_cancel(gcs: State<'_, Gcs>, system_id: u8) -> Result<(), AppError> {
    tracing::info!(system_id, "mission cancel");
    Ok(gcs.0.cancel_mission(system_id)?)
}

/// Turns a group of a vehicle's messages that only some pages show
/// (sensors, servo outputs) on while such a page is open, and back to the
/// vehicle's own rate when it closes.
#[tauri::command]
pub fn set_page_streams(
    gcs: State<'_, Gcs>,
    system_id: u8,
    group: StreamGroup,
    enabled: bool,
) -> Result<(), AppError> {
    tracing::debug!(system_id, ?group, enabled, "page streams");
    Ok(gcs.0.set_page_streams(system_id, group, enabled)?)
}

/// Downloads every parameter of a vehicle (over FTP when it can). Progress
/// shows in the vehicle's snapshot; a second call joins the running download.
#[tauri::command]
pub async fn params_download(gcs: State<'_, Gcs>, system_id: u8) -> Result<ParamResult, AppError> {
    tracing::info!(system_id, "parameter download");
    Ok(gcs.0.params(system_id, ParamOp::Download).await?)
}

/// The parameters downloaded last from a vehicle, kept current with the
/// values it announced since.
#[tauri::command]
pub async fn params_get(gcs: State<'_, Gcs>, system_id: u8) -> Result<ParamResult, AppError> {
    Ok(gcs.0.params(system_id, ParamOp::Get).await?)
}

/// Streams attitude samples for the HUD, at most 30 per second.
#[tauri::command]
pub fn subscribe_attitude(gcs: State<'_, Gcs>, on_attitude: Channel<Vec<AttitudeSample>>) {
    let mut attitude = gcs.0.subscribe_attitude();
    tauri::async_runtime::spawn(async move {
        while attitude.changed().await.is_ok() {
            let samples = attitude.borrow_and_update().clone();
            if on_attitude.send(samples).is_err() {
                break;
            }
        }
    });
}

/// Streams vehicle messages for the console: the backlog first, then new or
/// updated messages in batches (at most 5 per second).
#[tauri::command]
pub fn subscribe_messages(gcs: State<'_, Gcs>, on_messages: Channel<Vec<StatusMessage>>) {
    let handle = gcs.0.clone();
    let (backlog, mut feed) = handle.subscribe_messages();
    tauri::async_runtime::spawn(async move {
        if on_messages.send(backlog).is_err() {
            return;
        }
        loop {
            let batch = match feed.recv().await {
                Ok(batch) => batch,
                // Fell behind: send everything again; the UI merges by seq.
                Err(RecvError::Lagged(_)) => handle.message_backlog(),
                Err(RecvError::Closed) => break,
            };
            if on_messages.send(batch).is_err() {
                break;
            }
        }
    });
}

/// Watches the MAVLink traffic for the inspector page: streams who sends
/// what, how often, and the fields of the picked message, 4 times a second.
/// Returns the session to close; opening again ends the one before.
#[tauri::command]
pub fn open_inspector(gcs: State<'_, Gcs>, on_snapshot: Channel<InspectorSnapshot>) -> Result<u32, AppError> {
    let handle = gcs.0.clone();
    let (session, mut feed) = handle.open_inspector()?;
    tauri::async_runtime::spawn(async move {
        // Until the core has opened this session, the feed shows an older one.
        let mut open = false;
        while feed.changed().await.is_ok() {
            let current = feed.borrow_and_update().clone();
            match current {
                Some((id, snapshot)) if id == session => {
                    open = true;
                    if on_snapshot.send(snapshot).is_err() {
                        // The window went away without closing the page.
                        let _ = handle.close_inspector(session);
                        break;
                    }
                }
                // Sessions only count up: a newer page has taken over.
                Some((id, _)) if id > session => break,
                _ if open => break,
                _ => {}
            }
        }
    });
    Ok(session)
}

/// Stops watching, unless another page has opened the inspector since.
#[tauri::command]
pub fn close_inspector(gcs: State<'_, Gcs>, session: u32) -> Result<(), AppError> {
    Ok(gcs.0.close_inspector(session)?)
}

/// Picks the message whose fields the inspector streams.
#[tauri::command]
pub fn inspect_message(gcs: State<'_, Gcs>, key: Option<MessageKey>) -> Result<(), AppError> {
    Ok(gcs.0.inspect_message(key)?)
}

/// Starts the inspector's counts from zero again.
#[tauri::command]
pub fn clear_inspector(gcs: State<'_, Gcs>) -> Result<(), AppError> {
    Ok(gcs.0.clear_inspector()?)
}

/// Flight modes a pilot may select on this kind of vehicle, from the
/// ArduPilot mode tables. Modes the autopilot enters only by itself
/// (INITIALISING, AVOID_ADSB) and Q modes on a plain Plane are left out.
#[tauri::command]
pub fn flight_modes(class: VehicleClass) -> Vec<FlightMode> {
    const NOT_SELECTABLE: [&str; 2] = ["INITIALISING", "AVOID_ADSB"];
    let Some(table) = gcs_core::modes::table(class) else {
        return Vec::new();
    };
    table
        .iter()
        .filter(|(_, name)| !NOT_SELECTABLE.contains(name))
        .filter(|(_, name)| {
            class != VehicleClass::Plane || !(name.starts_with('Q') || name.contains("QLAND"))
        })
        .map(|(number, name)| FlightMode {
            number: *number,
            name: (*name).to_owned(),
        })
        .collect()
}

/// Size of the map tile cache.
#[tauri::command]
pub async fn tile_cache_info(tiles: State<'_, Tiles>) -> Result<TileCacheInfo, AppError> {
    let tiles = tiles.inner().clone();
    tokio::task::spawn_blocking(move || tiles.info())
        .await
        .map_err(|err| AppError::Io(err.to_string()))
}

/// Deletes every cached map tile.
#[tauri::command]
pub async fn clear_tile_cache(tiles: State<'_, Tiles>) -> Result<(), AppError> {
    tracing::info!("clear tile cache");
    let tiles = tiles.inner().clone();
    tokio::task::spawn_blocking(move || tiles.clear())
        .await
        .map_err(|err| AppError::Io(err.to_string()))??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_planes_get_no_q_modes() {
        let names = |c| flight_modes(c).into_iter().map(|m| m.name).collect::<Vec<_>>();
        let plane = names(VehicleClass::Plane);
        assert!(plane.contains(&"FBWA".to_owned()));
        assert!(!plane.iter().any(|n| n.starts_with('Q')));
        assert!(!plane.contains(&"INITIALISING".to_owned()));
        assert!(names(VehicleClass::QuadPlane).contains(&"QLOITER".to_owned()));
        assert!(names(VehicleClass::Copter).contains(&"GUIDED".to_owned()));
        assert!(names(VehicleClass::Sub).is_empty());
    }
}
