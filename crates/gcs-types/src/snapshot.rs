//! The state the core publishes to the UI.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::link::{LinkInfo, OutputInfo, TlogInfo};
use crate::update::UpdateBlocker;
use crate::vehicle::{GcsWarning, VehicleInfo};

/// Everything the connection UI needs, published a few times per second and
/// whenever something changes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct GcsSnapshot {
    pub links: Vec<LinkInfo>,
    pub outputs: Vec<OutputInfo>,
    pub vehicles: Vec<VehicleInfo>,
    pub tlog: Option<TlogInfo>,
    pub warnings: Vec<GcsWarning>,
    /// What goes on with a vehicle that closing the app would cut off.
    pub update_blocker: Option<UpdateBlocker>,
}
