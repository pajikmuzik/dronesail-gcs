//! Parameter metadata (ADR 0007): the `apm.pdef.xml` files bundled with the
//! app, and the ones the pilot downloads for a firmware version, cached in
//! the app cache directory. Parsed sets are kept in memory.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gcs_core::param_meta::{metadata_url, parse_pdef, vehicle_for, version_for_firmware};
use gcs_types::{MetaError, MetaSource, MetaVehicle, ParamMeta, ParamMetaResult, ParamMetaSet};
use tauri::State;

use crate::error::AppError;
use crate::gcs::Gcs;
use crate::whole_file;

/// The stable release the bundled files describe (`tools/param-meta/update.sh`).
const BUNDLED_VERSION: &str = include_str!("../resources/param-meta/version.txt");
/// A metadata file is about 3 MB.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// Larger than any real `apm.pdef.xml`.
const MAX_DOWNLOAD_BYTES: usize = 32 * 1024 * 1024;

fn bundled_gz(vehicle: MetaVehicle) -> &'static [u8] {
    match vehicle {
        MetaVehicle::Copter => include_bytes!("../resources/param-meta/copter.xml.gz"),
        MetaVehicle::Plane => include_bytes!("../resources/param-meta/plane.xml.gz"),
        MetaVehicle::Rover => include_bytes!("../resources/param-meta/rover.xml.gz"),
        MetaVehicle::Sub => include_bytes!("../resources/param-meta/sub.xml.gz"),
    }
}

pub fn bundled_version() -> &'static str {
    BUNDLED_VERSION.trim()
}

type Key = (MetaVehicle, String, MetaSource);

/// Metadata sets, parsed once.
#[derive(Debug)]
pub struct ParamMetaStore {
    dir: PathBuf,
    client: reqwest::Client,
    sets: Mutex<HashMap<Key, Arc<ParamMetaSet>>>,
}

impl ParamMetaStore {
    pub fn new(dir: PathBuf) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(crate::identity::USER_AGENT)
            .timeout(DOWNLOAD_TIMEOUT)
            .build()
            .unwrap_or_else(|err| {
                tracing::error!(%err, "metadata HTTP client setup failed; using defaults");
                reqwest::Client::new()
            });
        Self {
            dir,
            client,
            sets: Mutex::new(HashMap::new()),
        }
    }

    fn cached_path(&self, vehicle: MetaVehicle, version: &str) -> PathBuf {
        self.dir.join(format!("{}-{version}.xml.gz", vehicle.slug()))
    }

    fn remembered(&self, key: &Key) -> Option<Arc<ParamMetaSet>> {
        self.sets.lock().ok()?.get(key).cloned()
    }

    fn remember(&self, key: Key, set: ParamMetaSet) -> Arc<ParamMetaSet> {
        let set = Arc::new(set);
        if let Ok(mut sets) = self.sets.lock() {
            sets.insert(key, set.clone());
        }
        set
    }

    /// The downloaded set for this version if there is one, else the bundled
    /// set.
    pub async fn best(
        &self,
        vehicle: MetaVehicle,
        version: Option<&str>,
    ) -> Result<Arc<ParamMetaSet>, MetaError> {
        if let Some(version) = version {
            let key = (vehicle, version.to_owned(), MetaSource::Downloaded);
            if let Some(set) = self.remembered(&key) {
                return Ok(set);
            }
            let path = self.cached_path(vehicle, version);
            if let Ok(gz) = tokio::fs::read(&path).await {
                match parse_gz(gz, vehicle, version.to_owned(), MetaSource::Downloaded).await {
                    Ok(set) => return Ok(self.remember(key, set)),
                    Err(error) => {
                        tracing::warn!(?error, path = %path.display(), "cached metadata unreadable")
                    }
                }
            }
        }
        let key = (vehicle, bundled_version().to_owned(), MetaSource::Bundled);
        if let Some(set) = self.remembered(&key) {
            return Ok(set);
        }
        let set = parse_gz(
            bundled_gz(vehicle).to_vec(),
            vehicle,
            bundled_version().to_owned(),
            MetaSource::Bundled,
        )
        .await?;
        Ok(self.remember(key, set))
    }

    /// Downloads, checks and caches the file for a version.
    pub async fn download(
        &self,
        vehicle: MetaVehicle,
        version: &str,
    ) -> Result<Arc<ParamMetaSet>, MetaError> {
        let url = metadata_url(vehicle, version);
        tracing::info!(%url, "downloading parameter metadata");
        let network = |e: reqwest::Error| MetaError::Network {
            message: e.to_string(),
        };
        let response = self.client.get(&url).send().await.map_err(network)?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(MetaError::NotPublished {
                version: version.to_owned(),
            });
        }
        let mut response = response.error_for_status().map_err(network)?;
        // The cap holds while reading, not after: a reply that says or turns
        // out to be too large is dropped before it fills memory.
        let declared = response.content_length().unwrap_or(0);
        if declared > MAX_DOWNLOAD_BYTES as u64 {
            return Err(too_large(declared));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            push_capped(&mut body, &chunk, MAX_DOWNLOAD_BYTES)?;
        }
        let (set, gz) = tauri::async_runtime::spawn_blocking({
            let version = version.to_owned();
            move || -> Result<(ParamMetaSet, Vec<u8>), MetaError> {
                let (params, gz) = prepare_download(body)?;
                let set = ParamMetaSet {
                    vehicle,
                    version,
                    source: MetaSource::Downloaded,
                    params,
                };
                Ok((set, gz))
            }
        })
        .await
        .map_err(invalid)??;
        let path = self.cached_path(vehicle, version);
        let file = path.clone();
        let written = tauri::async_runtime::spawn_blocking(move || whole_file::write(&file, &gz)).await;
        if let Err(err) = written.map_err(std::io::Error::other).and_then(|r| r) {
            // Still usable this session.
            tracing::warn!(%err, path = %path.display(), "metadata not cached");
        }
        tracing::info!(
            ?vehicle,
            version,
            count = set.params.len(),
            "parameter metadata downloaded"
        );
        Ok(self.remember((vehicle, version.to_owned(), MetaSource::Downloaded), set))
    }
}

fn too_large(bytes: u64) -> MetaError {
    MetaError::Invalid {
        message: format!("larger than {MAX_DOWNLOAD_BYTES} bytes ({bytes})"),
    }
}

/// Adds one chunk of a download, refusing it once the total passes `max`.
fn push_capped(body: &mut Vec<u8>, chunk: &[u8], max: usize) -> Result<(), MetaError> {
    let total = body.len() + chunk.len();
    if total > max {
        return Err(too_large(total as u64));
    }
    body.extend_from_slice(chunk);
    Ok(())
}

/// Parses a downloaded `apm.pdef.xml` and gzips it for the cache. The file
/// must be valid UTF-8: the cache is read back strictly, so a file accepted
/// here leniently would be thrown away at the next start.
fn prepare_download(body: Vec<u8>) -> Result<(Vec<ParamMeta>, Vec<u8>), MetaError> {
    let xml = String::from_utf8(body).map_err(invalid)?;
    let params = parse_pdef(&xml).map_err(invalid)?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(xml.as_bytes()).map_err(invalid)?;
    let gz = gz.finish().map_err(invalid)?;
    Ok((params, gz))
}

fn invalid(e: impl std::fmt::Display) -> MetaError {
    MetaError::Invalid {
        message: e.to_string(),
    }
}

async fn parse_gz(
    gz: Vec<u8>,
    vehicle: MetaVehicle,
    version: String,
    source: MetaSource,
) -> Result<ParamMetaSet, MetaError> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut xml = String::new();
        flate2::read::GzDecoder::new(&gz[..])
            .read_to_string(&mut xml)
            .map_err(invalid)?;
        let params = parse_pdef(&xml).map_err(invalid)?;
        Ok(ParamMetaSet {
            vehicle,
            version,
            source,
            params,
        })
    })
    .await
    .map_err(invalid)?
}

/// The vehicle's metadata family and the metadata version of its firmware.
fn vehicle_of(gcs: &Gcs, system_id: u8) -> Result<(MetaVehicle, Option<String>), MetaError> {
    let snapshot = gcs.0.subscribe().borrow().clone();
    let v = snapshot
        .vehicles
        .iter()
        .find(|v| v.system_id == system_id)
        .ok_or(MetaError::NoVehicle)?;
    let vehicle = vehicle_for(v.class).ok_or(MetaError::UnsupportedVehicle)?;
    Ok((vehicle, v.firmware_version.as_deref().map(version_for_firmware)))
}

fn done(set: &ParamMetaSet, available: Option<String>) -> ParamMetaResult {
    ParamMetaResult::Done {
        matches_firmware: available.as_deref() == Some(set.version.as_str()),
        meta: set.clone(),
        available_version: available,
    }
}

/// The best metadata for a vehicle: downloaded for its firmware version if
/// the pilot fetched it before, else the bundled set. Never downloads.
#[tauri::command]
pub async fn param_meta_get(
    gcs: State<'_, Gcs>,
    store: State<'_, ParamMetaStore>,
    system_id: u8,
) -> Result<ParamMetaResult, AppError> {
    let (vehicle, available) = match vehicle_of(&gcs, system_id) {
        Ok(v) => v,
        Err(error) => return Ok(ParamMetaResult::Failed { error }),
    };
    Ok(match store.best(vehicle, available.as_deref()).await {
        Ok(set) => done(&set, available),
        Err(error) => ParamMetaResult::Failed { error },
    })
}

/// Downloads the metadata for the vehicle's firmware version (the pilot
/// asked for it) and keeps it for next time.
#[tauri::command]
pub async fn param_meta_download(
    gcs: State<'_, Gcs>,
    store: State<'_, ParamMetaStore>,
    system_id: u8,
) -> Result<ParamMetaResult, AppError> {
    let (vehicle, available) = match vehicle_of(&gcs, system_id) {
        Ok(v) => v,
        Err(error) => return Ok(ParamMetaResult::Failed { error }),
    };
    let Some(version) = available.clone() else {
        return Ok(ParamMetaResult::Failed {
            error: MetaError::UnknownFirmware,
        });
    };
    Ok(match store.download(vehicle, &version).await {
        Ok(set) => done(&set, available),
        Err(error) => {
            tracing::warn!(?error, ?vehicle, version, "metadata download failed");
            ParamMetaResult::Failed { error }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_a_download_once_it_passes_the_cap() {
        let mut body = Vec::new();
        push_capped(&mut body, &[0; 6], 10).expect("fits");
        assert!(matches!(
            push_capped(&mut body, &[0; 5], 10),
            Err(MetaError::Invalid { .. })
        ));
        assert_eq!(body.len(), 6, "the chunk past the cap is not kept");
    }

    #[test]
    fn refuses_a_download_that_is_not_utf8() {
        let mut xml = br#"<paramfile><parameters name="X"><param name="ArduCopter:A" humanName=""#.to_vec();
        xml.push(0xff);
        xml.extend_from_slice(br#"" documentation="" user="Standard"/></parameters></paramfile>"#);
        assert!(matches!(prepare_download(xml), Err(MetaError::Invalid { .. })));
    }

    #[tokio::test]
    async fn every_bundled_file_parses() {
        let store = ParamMetaStore::new(std::env::temp_dir().join("dronesail-meta-test-unused"));
        for vehicle in MetaVehicle::ALL {
            let set = store.best(vehicle, None).await.expect("bundled set");
            assert_eq!(set.source, MetaSource::Bundled);
            assert_eq!(set.version, bundled_version());
            assert!(set.params.len() > 1000, "{vehicle:?}: {}", set.params.len());
        }
        let copter = store.best(MetaVehicle::Copter, None).await.unwrap();
        // Copter 4.7 renamed RTL_ALT (cm) to RTL_ALT_M (m).
        let rtl = copter
            .params
            .iter()
            .find(|p| p.name == "RTL_ALT_M")
            .expect("RTL_ALT_M");
        assert!(rtl.units.is_some() && rtl.min.is_some());
        let frame = copter
            .params
            .iter()
            .find(|p| p.name == "FRAME_CLASS")
            .expect("FRAME_CLASS");
        assert!(frame.reboot_required && !frame.options.is_empty());
    }

    #[tokio::test]
    async fn prefers_a_cached_download_for_the_version() {
        let dir = tempfile::tempdir().unwrap();
        let store = ParamMetaStore::new(dir.path().to_owned());
        let xml = r#"<paramfile><param name="ArduCopter:ONLY_ME" humanName="x" documentation="y" user="Standard"/></paramfile>"#;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(xml.as_bytes()).unwrap();
        whole_file::write(
            &store.cached_path(MetaVehicle::Copter, "4.6.2"),
            &gz.finish().unwrap(),
        )
        .unwrap();
        let set = store.best(MetaVehicle::Copter, Some("4.6.2")).await.unwrap();
        assert_eq!(
            (set.source, set.version.as_str()),
            (MetaSource::Downloaded, "4.6.2")
        );
        assert_eq!(set.params[0].name, "ONLY_ME");
        let other = store.best(MetaVehicle::Copter, Some("4.5.7")).await.unwrap();
        assert_eq!(other.source, MetaSource::Bundled);
    }
}
