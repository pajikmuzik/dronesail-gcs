import { describe, expect, it, vi } from 'vitest'
import { AttitudeFeed } from './attitudeFeed'
import { Track } from './track'
import { actionsFor } from './vehicleActions'
import { batteryStatus, gpsStatus, staleAfter, vibrationStatus } from './tileStatus'
import { gps as fixtureGps } from '@/test/gcsFixtures'

describe('tile status', () => {
  it('rates GPS by fix and HDOP, and leaves unknown alone', () => {
    expect(gpsStatus(null)).toBeUndefined()
    const gps = fixtureGps()
    expect(gpsStatus(gps)).toBe('ok')
    expect(gpsStatus({ ...gps, hdop: 3.1 })).toBe('warn')
    expect(gpsStatus({ ...gps, fix: 'fix2d' })).toBe('warn')
    expect(gpsStatus({ ...gps, fix: 'no_fix' })).toBe('bad')
  })

  it('rates the battery only when the remaining charge is known', () => {
    const battery = {
      voltage_v: 12.1,
      current_a: 3,
      remaining_pct: 80,
      consumed_mah: null,
      temperature_c: null,
      age_ms: 0,
    }
    expect(batteryStatus(battery)).toBe('ok')
    expect(batteryStatus({ ...battery, remaining_pct: 30 })).toBe('warn')
    expect(batteryStatus({ ...battery, remaining_pct: 10 })).toBe('bad')
    expect(batteryStatus({ ...battery, remaining_pct: null })).toBeUndefined()
    // On USB alone: a full count, but no battery.
    expect(batteryStatus({ ...battery, voltage_v: 0 })).toBeUndefined()
    expect(batteryStatus({ ...battery, voltage_v: 0, remaining_pct: 10 })).toBe('bad')
    expect(batteryStatus({ ...battery, voltage_v: null })).toBe('ok')
  })

  it('rates vibration on the worst axis', () => {
    const vib = {
      x_mps2: 5,
      y_mps2: 8,
      z_mps2: 12,
      clipping: [0, 0, 0] as [number, number, number],
      age_ms: 0,
    }
    expect(vibrationStatus(vib)).toBe('ok')
    expect(vibrationStatus({ ...vib, z_mps2: 45 })).toBe('warn')
    expect(vibrationStatus({ ...vib, x_mps2: 70 })).toBe('bad')
  })

  it('gives low-bandwidth links more time before data is stale', () => {
    expect(staleAfter(200, false)).toBe(1500)
    expect(staleAfter(1000, false)).toBe(2500)
    expect(staleAfter(200, true)).toBe(6000)
  })
})

describe('Track', () => {
  it('skips points closer than the minimum step and keeps a capped history', () => {
    const track = new Track(3, 1)
    expect(track.add(8.5, 47.2)).toBe(true)
    expect(track.add(8.5, 47.2000001)).toBe(false) // ~1 cm
    track.add(8.5, 47.2001)
    track.add(8.5, 47.2002)
    track.add(8.5, 47.2003)
    expect(track.length).toBe(3)
    expect(track.geojson().geometry.coordinates[0]).toEqual([8.5, 47.2001])
  })
})

describe('AttitudeFeed', () => {
  it('follows only the selected vehicle and interpolates between samples', () => {
    const feed = new AttitudeFeed()
    feed.select(1)
    feed.push([{ system_id: 2, roll_rad: 1, pitch_rad: 0, yaw_rad: 0 }], 0)
    expect(feed.sample(0)).toBeNull()
    feed.push([{ system_id: 1, roll_rad: 0, pitch_rad: 0, yaw_rad: 0 }], 0)
    feed.push([{ system_id: 1, roll_rad: 0.2, pitch_rad: 0, yaw_rad: 0 }], 50)
    expect(feed.sample(75)?.roll).toBeCloseTo(0.1)
    feed.select(2)
    expect(feed.sample(100)).toBeNull()
  })

  it('says when there is something new to draw, and when no more', () => {
    const feed = new AttitudeFeed()
    const changed = vi.fn()
    const stop = feed.onChange(changed)
    expect(feed.settled(0)).toBe(true)
    feed.select(1)
    feed.push([{ system_id: 1, roll_rad: 0, pitch_rad: 0, yaw_rad: 0 }], 0)
    feed.push([{ system_id: 2, roll_rad: 0, pitch_rad: 0, yaw_rad: 0 }], 10)
    feed.push([{ system_id: 1, roll_rad: 0.2, pitch_rad: 0, yaw_rad: 0 }], 50)
    expect(changed).toHaveBeenCalledTimes(3)
    expect(feed.settled(75)).toBe(false)
    expect(feed.settled(100)).toBe(true)
    stop()
    feed.select(null)
    expect(changed).toHaveBeenCalledTimes(3)
  })
})

describe('vehicle actions', () => {
  it('matches the controls to the vehicle family', () => {
    expect(actionsFor('copter')).toMatchObject({ takeoff: true, land: true, hold: false })
    expect(actionsFor('plane')).toMatchObject({ takeoff: true, takeoffUsesParam: true, land: false })
    expect(actionsFor('quad_plane')).toMatchObject({ takeoff: true, takeoffUsesParam: false, land: true })
    expect(actionsFor('rover')).toMatchObject({
      takeoff: false,
      land: false,
      hold: true,
      changeAltitude: false,
    })
    expect(actionsFor('other')).toMatchObject({ rtl: false, flyTo: false })
  })
})
