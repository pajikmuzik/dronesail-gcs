import { beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { flushPromises } from '@vue/test-utils'
import { emptySnapshot, type ActionRequest, type ActionResult, type VehicleInfo } from '@/services/gcsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { useParamsStore } from '@/stores/params'
import { useVehicleReboot } from './useVehicleReboot'

const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
}))

function setup(v: VehicleInfo | null) {
  let api!: ReturnType<typeof useVehicleReboot>
  const Host = defineComponent(() => {
    api = useVehicleReboot()
    return () => h('div')
  })
  mountWithApp(Host)
  useGcsStore().snapshot = { ...emptySnapshot(), links: v ? [link()] : [], vehicles: v ? [v] : [] }
  const params = useParamsStore()
  const cleared = vi.spyOn(params, 'clearRebootNeeded')
  return { api, cleared }
}

describe('useVehicleReboot', () => {
  beforeEach(() => vehicleAction.mockReset())

  it('allows a reboot only for a connected, fresh, disarmed vehicle', () => {
    expect(setup(null).api.canReboot.value).toBe(false)
    expect(setup(vehicle({ stale: true })).api.canReboot.value).toBe(false)
    expect(setup(vehicle({ armed: true })).api.canReboot.value).toBe(false)
    expect(setup(vehicle()).api.canReboot.value).toBe(true)
  })

  it('sends one reboot and clears the reboot list when it is accepted', async () => {
    let finish!: (r: ActionResult) => void
    vehicleAction.mockReturnValue(new Promise((resolve) => (finish = resolve)))
    const { api, cleared } = setup(vehicle())
    const first = api.reboot()
    // While the command is in flight a second confirm sends nothing.
    expect(api.rebooting.value).toBe(true)
    expect(api.canReboot.value).toBe(false)
    await api.reboot()
    finish({ outcome: 'accepted' })
    await first
    await flushPromises()
    expect(vehicleAction).toHaveBeenCalledTimes(1)
    expect(vehicleAction.mock.calls[0]?.[0]).toMatchObject({ system_id: 1, action: { kind: 'reboot' } })
    expect(cleared).toHaveBeenCalledTimes(1)
  })

  it('keeps the reboot list when the reboot is not accepted, and sends nothing while armed', async () => {
    vehicleAction.mockResolvedValue({ outcome: 'timed_out', command: 'PREFLIGHT_REBOOT_SHUTDOWN' })
    const ok = setup(vehicle())
    await ok.api.reboot()
    expect(ok.cleared).not.toHaveBeenCalled()

    vehicleAction.mockClear()
    const armed = setup(vehicle({ armed: true }))
    await armed.api.reboot()
    expect(vehicleAction).not.toHaveBeenCalled()
  })
})
