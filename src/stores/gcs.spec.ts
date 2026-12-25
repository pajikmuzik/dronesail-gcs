import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { emptySnapshot, type LinkRequest, type LinkType } from '@/services/gcsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { useGcsStore } from './gcs'
import { useSettingsStore } from './settings'

vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  openLink: vi.fn().mockResolvedValue(1),
}))

describe('gcs store', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('summarises the links for the dock', () => {
    const gcs = useGcsStore()
    expect(gcs.summary).toBe('none')

    gcs.snapshot = { ...emptySnapshot(), links: [link({ state: 'awaiting_heartbeat' })] }
    expect(gcs.summary).toBe('connecting')

    gcs.snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle()] }
    expect(gcs.summary).toBe('connected')
    expect(gcs.activeVehicle?.mode_name).toBe('LOITER')

    gcs.snapshot = { ...emptySnapshot(), links: [link(), link({ id: 2, state: 'reconnecting' })] }
    expect(gcs.summary).toBe('degraded')

    gcs.snapshot = { ...emptySnapshot(), links: [link({ state: 'link_lost' })] }
    expect(gcs.summary).toBe('lost')
  })

  it('keeps the vehicle in use when another one turns up', () => {
    const gcs = useGcsStore()
    const show = (...ids: number[]) => {
      gcs.snapshot = { ...emptySnapshot(), vehicles: ids.map((system_id) => vehicle({ system_id })) }
      return gcs.activeVehicle?.system_id ?? null
    }
    expect(show()).toBeNull()
    expect(show(5)).toBe(5)
    // The list is sorted by id, so the new one comes first.
    expect(show(1, 5)).toBe(5)
    expect(show(1, 5, 9)).toBe(5)
    // Its link was closed.
    expect(show(1, 9)).toBe(1)
    expect(show()).toBeNull()
    expect(show(9)).toBe(9)
  })

  it('keeps the vehicle in use while it is silent', () => {
    const gcs = useGcsStore()
    gcs.snapshot = { ...emptySnapshot(), vehicles: [vehicle({ system_id: 5 })] }
    expect(gcs.activeVehicle?.system_id).toBe(5)
    const silent = vehicle({ system_id: 5, stale: true, heartbeat_age_ms: 60_000 })
    gcs.snapshot = { ...emptySnapshot(), vehicles: [vehicle({ system_id: 1 }), silent] }
    expect(gcs.activeVehicle).toEqual(silent)
  })

  it('saves connections in settings, replacing one with the same name', async () => {
    const gcs = useGcsStore()
    const request = { config: link().config, stream_profile: 'normal' as const, name: null }
    await gcs.saveLink('SITL', request)
    await gcs.saveLink('SITL', { ...request, stream_profile: 'low_bandwidth' })
    const { useSettingsStore } = await import('./settings')
    const saved = useSettingsStore().settings.saved_links
    expect(saved).toHaveLength(1)
    expect(saved[0]?.request.stream_profile).toBe('low_bandwidth')
    await gcs.forgetLink('SITL')
    expect(useSettingsStore().settings.saved_links).toHaveLength(0)
  })

  it('remembers the type of the last connection', async () => {
    const gcs = useGcsStore()
    const settings = useSettingsStore()
    const open = (config: LinkRequest['config'], type?: LinkType) =>
      gcs.openLink({ config, stream_profile: 'normal', name: null }, type)
    await open({ kind: 'serial', port: 'COM4', baud: 115200 })
    expect(settings.settings.last_link_type).toBe('serial')
    await open({ kind: 'udp_listen', bind_host: '0.0.0.0', port: 14550 })
    expect(settings.settings.last_link_type).toBe('udp')
    await open({ kind: 'tcp', host: '127.0.0.1', port: 5760 }, 'sitl')
    expect(settings.settings.last_link_type).toBe('sitl')
    await open({ kind: 'replay', path: 'a.tlog', speed: 1 })
    expect(settings.settings.last_link_type).toBe('sitl')
  })

  it('knows which link goes to a simulator it started', () => {
    const gcs = useGcsStore()
    gcs.sitl = {
      ardupilot_dir: '/ap',
      available: ['copter'],
      running: [{ instance: 1, vehicle: 'copter', tcp_port: 5770, link_id: 7 }],
      last_exit: null,
    }
    expect(gcs.sitlForLink(7)?.tcp_port).toBe(5770)
    expect(gcs.sitlForLink(1)).toBeNull()
  })
})
