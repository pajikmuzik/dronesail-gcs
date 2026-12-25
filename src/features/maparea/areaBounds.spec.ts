import { describe, expect, it } from 'vitest'
import { areaOutlines, boundsBetween, groundSize } from './areaBounds'

describe('boundsBetween', () => {
  it('takes the corners as they are', () => {
    expect(boundsBetween({ lng: 8.4, lat: 47.3 }, { lng: 8.7, lat: 47.1 })).toEqual({
      west_deg: 8.4,
      south_deg: 47.1,
      east_deg: 8.7,
      north_deg: 47.3,
    })
  })

  it('brings a repeated world back, and keeps an area across the 180° meridian recognisable', () => {
    expect(boundsBetween({ lng: 376, lat: 1 }, { lng: 377, lat: 0 })).toMatchObject({
      west_deg: 16,
      east_deg: 17,
    })
    // The core refuses it; it must not turn into another, valid area.
    const across = boundsBetween({ lng: 179, lat: 1 }, { lng: 182, lat: 0 })
    expect(across.west_deg < -180 || across.east_deg > 180).toBe(true)
  })

  it('stays on the map when zoomed far out', () => {
    expect(boundsBetween({ lng: -300, lat: 89 }, { lng: 300, lat: -89 })).toEqual({
      west_deg: -180,
      south_deg: -85,
      east_deg: 180,
      north_deg: 85,
    })
  })
})

describe('groundSize', () => {
  it('measures width in the middle and height', () => {
    const { width_m, height_m } = groundSize({ west_deg: 16, south_deg: 49, east_deg: 17, north_deg: 50 })
    expect(width_m / 1000).toBeCloseTo(72.2, 0)
    expect(height_m / 1000).toBeCloseTo(111.2, 0)
  })

  it('does not take the short way around the globe', () => {
    const { width_m } = groundSize({ west_deg: -180, south_deg: -1, east_deg: 180, north_deg: 1 })
    expect(width_m / 1000).toBeCloseTo(40030, -2)
  })
})

it('outlines each area as a closed ring', () => {
  const bounds = { west_deg: 1, south_deg: 2, east_deg: 3, north_deg: 4 }
  const [outline] = areaOutlines([{ id: 'a', name: 'A', bounds, bytes: 1, downloaded_unix_s: 0 }]).features
  const ring = (outline!.geometry as GeoJSON.Polygon).coordinates[0]!
  expect(ring).toHaveLength(5)
  expect(ring[0]).toEqual(ring[4])
})
