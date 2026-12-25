import { describe, expect, it } from 'vitest'
import type { ParamMeta } from '@/services/paramsApi'
import { oldParamMeta } from './oldParamMeta'

const speed: ParamMeta = {
  name: 'WP_SPD',
  display_name: 'Waypoint Horizontal Speed Target',
  description: 'Speed in m/s',
  units: 'm/s',
  unit_text: 'metres per second',
  min: 0.1,
  max: 20,
  increment: 0.5,
  options: [],
  bits: [],
  reboot_required: false,
  read_only: false,
  advanced: false,
}
const find = (name: string) => (name === 'WP_SPD' ? speed : undefined)

describe('oldParamMeta', () => {
  it('gives a replaced name its own unit and range', () => {
    expect(oldParamMeta('WPNAV_SPEED', find)).toMatchObject({
      name: 'WPNAV_SPEED',
      display_name: 'Waypoint Horizontal Speed Target',
      description: '',
      units: 'cm/s',
      min: 10,
      max: 2000,
    })
  })

  it('knows nothing about other names or vehicles', () => {
    expect(oldParamMeta('WP_SPD', find)).toBeUndefined()
    expect(oldParamMeta('LOIT_SPEED', find)).toBeUndefined()
  })
})
