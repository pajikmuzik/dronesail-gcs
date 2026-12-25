//! From a rectangle to the map tiles it needs.

use std::f64::consts::PI;

use gcs_types::MapBounds;
use pmtiles::{TileCoord, TileId};

use crate::MapError;

/// The world overview has every tile up to this zoom, so an area starts one
/// zoom further in.
pub const OVERVIEW_MAX_ZOOM: u8 = 5;
/// The publisher's most detailed zoom. The map draws closer zooms from it.
pub const MAX_ZOOM: u8 = 15;
/// Largest download for one area.
pub const MAX_AREA_BYTES: u64 = 500_000_000;
/// Checked before anything is listed. Far more tiles than fit in
/// [`MAX_AREA_BYTES`] on land; it bounds the work for an area at sea.
const MAX_AREA_TILES: u64 = 250_000;
/// Web Mercator ends here.
const MAX_LAT_DEG: f64 = 85.051_128;

/// The columns and rows of one zoom that a rectangle touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TileRect {
    x: (u32, u32),
    y: (u32, u32),
}

impl TileRect {
    fn of(bounds: &MapBounds, zoom: u8) -> Self {
        let (west, north) = tile_at(bounds.west_deg, bounds.north_deg, zoom);
        let (east, south) = tile_at(bounds.east_deg, bounds.south_deg, zoom);
        Self {
            x: (west, east),
            y: (north, south),
        }
    }

    fn count(self) -> u64 {
        let side = |(from, to): (u32, u32)| u64::from(to - from) + 1;
        side(self.x) * side(self.y)
    }

    fn contains(self, x: u32, y: u32) -> bool {
        (self.x.0..=self.x.1).contains(&x) && (self.y.0..=self.y.1).contains(&y)
    }
}

/// Column and row of the tile a position is in.
fn tile_at(lon_deg: f64, lat_deg: f64, zoom: u8) -> (u32, u32) {
    let side = 1u32 << zoom;
    let index = |part: f64| ((part * f64::from(side)).floor().max(0.0) as u32).min(side - 1);
    let lat = lat_deg.to_radians();
    (
        index((lon_deg + 180.0) / 360.0),
        index((1.0 - lat.tan().asinh() / PI) / 2.0),
    )
}

/// A rectangle with a size, within the map.
pub fn is_valid(bounds: &MapBounds) -> bool {
    let lon = -180.0..=180.0;
    let lat = -MAX_LAT_DEG..=MAX_LAT_DEG;
    // Not true for NaN either.
    bounds.west_deg < bounds.east_deg
        && bounds.south_deg < bounds.north_deg
        && lon.contains(&bounds.west_deg)
        && lon.contains(&bounds.east_deg)
        && lat.contains(&bounds.south_deg)
        && lat.contains(&bounds.north_deg)
}

/// Ids of every tile the area needs, in the order PMTiles keeps them.
pub fn tile_ids(bounds: &MapBounds) -> Result<Vec<TileId>, MapError> {
    if !is_valid(bounds) {
        return Err(MapError::BadArea);
    }
    let zooms = OVERVIEW_MAX_ZOOM + 1..=MAX_ZOOM;
    let count: u64 = zooms.clone().map(|z| TileRect::of(bounds, z).count()).sum();
    if count > MAX_AREA_TILES {
        return Err(MapError::TooLarge);
    }
    let mut ids = Vec::with_capacity(count as usize);
    for zoom in zooms {
        let rect = TileRect::of(bounds, zoom);
        for x in rect.x.0..=rect.x.1 {
            for y in rect.y.0..=rect.y.1 {
                let coord = TileCoord::new(zoom, x, y).map_err(|_| MapError::BadArea)?;
                ids.push(TileId::from(coord));
            }
        }
    }
    ids.sort_unstable_by_key(|id| id.value());
    Ok(ids)
}

/// Whether [`tile_ids`] of the area has this tile.
pub fn has_tile(bounds: &MapBounds, zoom: u8, x: u32, y: u32) -> bool {
    (OVERVIEW_MAX_ZOOM + 1..=MAX_ZOOM).contains(&zoom) && TileRect::of(bounds, zoom).contains(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const CANBERRA: MapBounds = MapBounds {
        west_deg: 149.02,
        south_deg: -35.37,
        east_deg: 149.24,
        north_deg: -35.19,
    };

    #[test]
    fn tiles_follow_the_web_mercator_grid() {
        // Canberra. The row by the other common formula, ln(tan + sec): 19819.83.
        assert_eq!(tile_at(149.13, -35.28, 15), (29958, 19819));
        assert_eq!(tile_at(-180.0, MAX_LAT_DEG, 3), (0, 0));
        assert_eq!(tile_at(180.0, -MAX_LAT_DEG, 3), (7, 7));
    }

    #[test]
    fn an_area_has_every_zoom_the_overview_lacks() {
        let ids = tile_ids(&CANBERRA).unwrap();
        // Counted separately, zooms 6 to 15: 1, 2, 2, 2, 2, 6, 12, 36, 121 and 441.
        assert_eq!(ids.len(), 625);
        assert!(ids.windows(2).all(|w| w[0].value() < w[1].value()));
        let zooms: Vec<u8> = ids.iter().map(|id| TileCoord::from(*id).z()).collect();
        assert_eq!((zooms[0], zooms[624]), (6, 15));
        for id in ids {
            let tile = TileCoord::from(id);
            assert!(has_tile(&CANBERRA, tile.z(), tile.x(), tile.y()));
        }
        assert!(!has_tile(&CANBERRA, 5, 29, 19), "the overview has it");
        assert!(!has_tile(&CANBERRA, 15, 29958 - 100, 19819));
    }

    #[test]
    fn refuses_what_is_no_rectangle_on_the_map() {
        let with = |west_deg, south_deg, east_deg, north_deg| MapBounds {
            west_deg,
            south_deg,
            east_deg,
            north_deg,
        };
        for bad in [
            with(17.0, 49.0, 16.0, 50.0),
            with(16.0, 50.0, 17.0, 49.0),
            with(16.0, 49.0, 16.0, 50.0),
            with(f64::NAN, 49.0, 17.0, 50.0),
            with(16.0, f64::NEG_INFINITY, 17.0, 50.0),
            with(179.0, 49.0, 181.0, 50.0),
            with(16.0, 49.0, 17.0, 89.0),
        ] {
            assert_eq!(tile_ids(&bad), Err(MapError::BadArea), "{bad:?}");
        }
    }

    #[test]
    fn a_huge_area_is_refused_before_its_tiles_are_listed() {
        let world = MapBounds {
            west_deg: -180.0,
            south_deg: -MAX_LAT_DEG,
            east_deg: 180.0,
            north_deg: MAX_LAT_DEG,
        };
        assert_eq!(tile_ids(&world), Err(MapError::TooLarge));
    }
}
