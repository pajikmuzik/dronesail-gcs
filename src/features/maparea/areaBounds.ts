import type { MapArea, MapBounds } from '@/services/offlineMapsApi'
import { distanceM } from '@/composables/useUnits'

/** Where the square world map ends. */
const MAX_LAT_DEG = 85

interface Point {
  lng: number
  lat: number
}

/**
 * The rectangle between two corners of a map that is not turned. The map
 * repeats sideways, so its longitudes may be whole turns away.
 */
export function boundsBetween(topLeft: Point, bottomRight: Point): MapBounds {
  const turns = Math.floor(((topLeft.lng + bottomRight.lng) / 2 + 180) / 360) * 360
  let west_deg = topLeft.lng - turns
  let east_deg = bottomRight.lng - turns
  // Far too large either way; within the map, that is also what the core says.
  if (east_deg - west_deg > 180) {
    west_deg = Math.max(-180, west_deg)
    east_deg = Math.min(180, east_deg)
  }
  const lat = (deg: number) => Math.min(MAX_LAT_DEG, Math.max(-MAX_LAT_DEG, deg))
  return { west_deg, south_deg: lat(bottomRight.lat), east_deg, north_deg: lat(topLeft.lat) }
}

/** Width (in the middle) and height on the ground, in metres. */
export function groundSize(b: MapBounds): { width_m: number; height_m: number } {
  const lat = (b.south_deg + b.north_deg) / 2
  const middle = (b.west_deg + b.east_deg) / 2
  // Half and half: across more than half the globe the short way is the other one.
  const width_m = distanceM(lat, b.west_deg, lat, middle) + distanceM(lat, middle, lat, b.east_deg)
  return { width_m, height_m: distanceM(b.south_deg, middle, b.north_deg, middle) }
}

/** The outlines of the downloaded areas. */
export function areaOutlines(areas: readonly MapArea[]): GeoJSON.FeatureCollection {
  return {
    type: 'FeatureCollection',
    features: areas.map(({ bounds: b }) => ({
      type: 'Feature',
      properties: {},
      geometry: {
        type: 'Polygon',
        coordinates: [
          [
            [b.west_deg, b.south_deg],
            [b.east_deg, b.south_deg],
            [b.east_deg, b.north_deg],
            [b.west_deg, b.north_deg],
            [b.west_deg, b.south_deg],
          ],
        ],
      },
    })),
  }
}
