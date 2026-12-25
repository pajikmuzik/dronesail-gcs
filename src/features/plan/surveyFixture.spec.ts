import { describe, expect, it } from 'vitest'
import { offsetM } from './geo'
import { surveyPath } from './survey'

/**
 * The survey mission flown by the SITL acceptance test (`sitl_survey` in
 * crates/gcs-core/tests/sitl.rs) comes from this generator: this test keeps
 * the committed file equal to what the generator makes. To rewrite it after
 * changing the generator: `npx vitest run surveyFixture -u`.
 */
const FIXTURE = '../../../crates/gcs-core/tests/fixtures/plans/survey-sitl.waypoints'

/** tools/sitl/common.sh default SITL_LOCATION (ArduPilot's own default). */
const HOME = { lat: -35.363261, lon: 149.16523, altMsl: 584 }
const ALT_M = 20
const AREA = [offsetM(HOME, 30, 20), offsetM(HOME, 150, 40), offsetM(HOME, 130, 140), offsetM(HOME, 20, 110)]
const OPTIONS = { spacingM: 25, angleDeg: 30, overshootM: 5 }

// MAV_FRAME: 0 global (AMSL), 2 mission, 3 global relative alt.
const line = (seq: number, frame: number, cmd: number, p1: number, lat: number, lon: number, alt: number) =>
  [
    seq,
    seq === 0 ? 1 : 0,
    frame,
    cmd,
    p1.toFixed(8),
    '0.00000000',
    '0.00000000',
    '0.00000000',
    lat.toFixed(8),
    lon.toFixed(8),
    alt.toFixed(6),
    1,
  ].join('\t')

function surveyMission(): string {
  const path = surveyPath(AREA, OPTIONS)
  const rows = [
    line(0, 0, 16, 0, HOME.lat, HOME.lon, HOME.altMsl), // home
    line(1, 3, 22, 0, 0, 0, ALT_M), // TAKEOFF
    ...path.map((p, i) => line(i + 2, 3, 16, 0, p.lat, p.lon, ALT_M)), // survey waypoints
    line(path.length + 2, 2, 20, 0, 0, 0, 0), // RTL
  ]
  return ['QGC WPL 110', ...rows, ''].join('\r\n')
}

describe('SITL survey fixture', () => {
  it('matches the survey generator', async () => {
    expect(surveyPath(AREA, OPTIONS).length).toBeGreaterThanOrEqual(8)
    await expect(surveyMission()).toMatchFileSnapshot(FIXTURE)
  })
})
