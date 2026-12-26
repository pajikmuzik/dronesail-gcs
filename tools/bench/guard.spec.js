import { beforeEach, describe, expect, it, vi } from 'vitest'
import source from './guard.js?raw'
import bindings from '../../src/bindings/index.ts?raw'

const SIMULATOR = { kind: 'tcp', host: '127.0.0.1', port: 5760 }
const USB = { kind: 'serial', port: '/dev/cu.usbmodem1', baud: 115200 }
const WRITES = ['params_set', 'vehicle_action', 'mission_upload']

/** A page with the guard in it; `links` is what the core reports. */
function page() {
  const invoke = vi.fn(async () => ({ outcome: 'done' }))
  const window = { __TAURI_INTERNALS__: { invoke } }
  new Function('window', source)(window)
  const channel = { onmessage: vi.fn() }
  return {
    invoke,
    bench: window.__bench,
    call: window.__guard,
    connect: async (...configs) => {
      for (const config of configs) await window.__guard('open_link', { request: { config } })
      await window.__guard('subscribe_gcs', { onSnapshot: channel })
      channel.onmessage({ links: configs.map((config) => ({ config })), vehicles: [] })
    },
    links: (...configs) => channel.onmessage({ links: configs.map((config) => ({ config })), vehicles: [] }),
  }
}

describe('bench guard', () => {
  let app
  beforeEach(() => {
    app = page()
  })

  const blocked = async (cmd, args = {}) => {
    app.invoke.mockClear()
    await expect(app.call(cmd, args)).rejects.toMatchObject({ message: expect.stringContaining(cmd) })
    expect(app.invoke).not.toHaveBeenCalled()
  }

  it.each(WRITES)('lets %s through to one simulator on this computer', async (cmd) => {
    await app.connect(SIMULATOR)
    await expect(app.call(cmd, {})).resolves.toEqual({ outcome: 'done' })
  })

  it.each([
    ['nothing connected', []],
    ['USB', [USB]],
    ['UDP', [{ kind: 'udp_listen', port: 14550 }]],
    ['TCP to another computer', [{ ...SIMULATOR, host: '192.168.1.5' }]],
    ['a simulator and USB', [SIMULATOR, USB]],
    ['two simulators', [SIMULATOR, { ...SIMULATOR, port: 5770 }]],
  ])('blocks every write with %s', async (_, configs) => {
    await app.connect(...configs)
    for (const cmd of WRITES) await blocked(cmd)
    expect(app.bench.blocked).toHaveLength(WRITES.length)
  })

  it('stays read-only for the simulator once a serial port was opened', async () => {
    await app.connect(USB)
    app.links(SIMULATOR)
    for (const cmd of WRITES) await blocked(cmd)
  })

  it.each(['firmware_flash', 'osd_menu_set', 'vehicle_file_upload', 'new_one'])(
    'never lets %s through, not even to a simulator',
    async (cmd) => {
      await app.connect(SIMULATOR)
      await blocked(cmd)
    },
  )

  it.each(['emergency_stop', 'force_arm', 'reboot_to_bootloader'])(
    'never lets the action %s through, not even to a simulator',
    async (kind) => {
      await app.connect(SIMULATOR)
      await blocked('vehicle_action', { request: { system_id: 1, action: { kind } } })
    },
  )

  it('lets a motor test through to a simulator only', async () => {
    const test = { request: { system_id: 1, action: { kind: 'motor_test_hold', motor: 1 } } }
    await app.connect(USB)
    await blocked('vehicle_action', test)
    app = page()
    await app.connect(SIMULATOR)
    await expect(app.call('vehicle_action', test)).resolves.toEqual({ outcome: 'done' })
  })

  it('reads over USB', async () => {
    await app.connect(USB)
    await expect(app.call('params_download', {})).resolves.toBeDefined()
  })

  it('lists only commands that the app has', () => {
    const lists = source.slice(source.indexOf('const READS'), source.indexOf('const MAX_BEATS'))
    const names = [...lists.matchAll(/'([a-z_]+)'/g)].map((match) => match[1])
    expect(names.length).toBeGreaterThan(30)
    expect(names.filter((name) => !bindings.includes(`"${name}"`))).toEqual([])
  })
})
