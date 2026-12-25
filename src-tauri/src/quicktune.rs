//! ArduPilot's QuickTune script from its repository to the vehicle (ADR 0029).
//!
//! The web view names only the vehicle: which file, from where and to which
//! folder is decided here, from the vehicle's own firmware version.

use std::time::Duration;

use gcs_core::quicktune;
use gcs_types::{FileError, QuickTuneError, QuickTuneOffer, QuickTuneResult, VehicleInfo};
use tauri::State;

use crate::download::{self, DownloadError};
use crate::error::AppError;
use crate::gcs::Gcs;

const TIMEOUT: Duration = Duration::from_secs(30);

fn vehicle(gcs: &Gcs, system_id: u8) -> Option<VehicleInfo> {
    let snapshot = gcs.0.subscribe().borrow().clone();
    snapshot
        .vehicles
        .iter()
        .find(|v| v.system_id == system_id)
        .cloned()
}

impl From<DownloadError> for QuickTuneError {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::NotPublished => Self::NotPublished,
            DownloadError::TooLarge { .. } => Self::WrongFile,
            DownloadError::Network { message } => Self::Network { message },
        }
    }
}

/// The script that fits a vehicle, to show before anything is downloaded.
#[tauri::command]
pub fn quicktune_offer(gcs: State<'_, Gcs>, system_id: u8) -> QuickTuneOffer {
    vehicle(&gcs, system_id).map_or(QuickTuneOffer::UnknownFirmware, |v| quicktune::offer(&v))
}

async fn fetch(offer: QuickTuneOffer) -> Result<Vec<u8>, QuickTuneError> {
    let QuickTuneOffer::Script { script } = offer else {
        return Err(QuickTuneError::NoScript);
    };
    let client = download::client(TIMEOUT).map_err(|e| QuickTuneError::Network {
        message: e.to_string(),
    })?;
    tracing::info!(url = %script.url, "downloading the QuickTune script");
    let data = download::get(&client, &script.url, quicktune::MAX_BYTES).await?;
    if quicktune::is_script(&script, &data) {
        Ok(data)
    } else {
        tracing::warn!(url = %script.url, bytes = data.len(), "not the QuickTune script expected");
        Err(QuickTuneError::WrongFile)
    }
}

/// Downloads the script, checks it and puts it on the vehicle.
#[tauri::command]
pub async fn quicktune_install(
    gcs: State<'_, Gcs>,
    system_id: u8,
    replace: bool,
) -> Result<QuickTuneResult, AppError> {
    let failed = |error| Ok(QuickTuneResult::Failed { error });
    let refused = |error| failed(QuickTuneError::Vehicle { error });
    let Some(vehicle) = vehicle(&gcs, system_id) else {
        return refused(FileError::NoVehicle);
    };
    // The core refuses the upload too; this only saves the download.
    if vehicle.armed {
        return refused(FileError::Armed);
    }
    let data = match fetch(quicktune::offer(&vehicle)).await {
        Ok(data) => data,
        Err(error) => return failed(error),
    };
    // The download takes a while, and the script and the "replace" were chosen for this board.
    if !self::vehicle(&gcs, system_id).is_some_and(|now| quicktune::same_board(&vehicle, &now)) {
        return refused(FileError::NoVehicle);
    }
    match quicktune::install(&gcs.0, system_id, data, replace).await? {
        Ok(()) => Ok(QuickTuneResult::Done),
        Err(error) => refused(error),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The real files: every known release, and one ArduPilot never made.
    #[tokio::test]
    #[ignore = "downloads from the internet"]
    async fn downloads_the_known_scripts() {
        for version in ["4.5.0", "4.5.7", "4.6.0", "4.6.3", "4.7.0", "4.7.3", "4.8.0-dev"] {
            let data = fetch(quicktune::offer_for(Some(version))).await;
            assert!(data.is_ok_and(|d| d.len() > 10_000), "{version}");
        }
        assert_eq!(
            fetch(quicktune::offer_for(Some("4.250.0"))).await,
            Err(QuickTuneError::NotPublished)
        );
        assert_eq!(
            fetch(quicktune::offer_for(Some("4.4.0"))).await,
            Err(QuickTuneError::NoScript)
        );
    }
}
