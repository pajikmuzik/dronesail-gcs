import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import type { ActionRequest, ActionResult, VehicleInfo } from '@/services/gcsApi'
import { emptySnapshot } from '@/services/gcsApi'
import { link, telemetry, vehicle, showFirstActive } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import { usePlanStore } from '@/stores/plan'
import { homeItem } from '@/features/plan/planModel'
import ActionsPanel from './ActionsPanel.vue'

const vehicleAction = vi.fn<(request: ActionRequest) => Promise<ActionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  vehicleAction: (request: ActionRequest) => vehicleAction(request),
  flightModes: async () => [
    { number: 0, name: 'STABILIZE' },
    { number: 3, name: 'AUTO' },
    { number: 4, name: 'GUIDED' },
    { number: 5, name: 'LOITER' },
  ],
}))

async function mountWith(
  v: VehicleInfo | null,
  layout?: { tiles: null; actions: string[]; actions_version: number },
) {
  const wrapper = mountWithApp(ActionsPanel, { attachTo: document.body })
  if (layout) useSettingsStore().settings.live_layouts = { copter: layout }
  useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: v ? [v] : [] }
  await flushPromises()
  return wrapper
}

const dialogButton = (text: string) =>
  [...document.querySelectorAll('[role="dialog"] button')].find(
    (b) => b.textContent?.trim() === text,
  ) as HTMLButtonElement

async function hold(element: Element, ms = 1600) {
  element.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
  vi.advanceTimersByTime(ms)
  await flushPromises()
}

describe('ActionsPanel', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
    vehicleAction.mockReset().mockResolvedValue({ outcome: 'accepted' })
  })
  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('shows the E-stop disabled while disarmed (no empty cell), and blocks takeoff', async () => {
    const wrapper = await mountWith(vehicle({ armed: false }))
    const slot = wrapper.get('[data-testid="estop-slot"]')
    expect(slot.classes()).not.toContain('invisible')
    expect(wrapper.get('[data-testid="estop-button"]').attributes('disabled')).toBeDefined()
    await hold(wrapper.get('[data-testid="estop-button"]').element)
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(wrapper.get('[data-action="takeoff"]').attributes('disabled')).toBeDefined()
    wrapper.unmount()
  })

  it('sends the E-stop as soon as the hold is complete, without a question', async () => {
    const wrapper = await mountWith(vehicle({ armed: true, class: 'copter' }))
    expect(wrapper.get('[data-testid="estop-button"]').attributes('disabled')).toBeUndefined()

    await hold(wrapper.get('[data-testid="estop-button"]').element, 1400)
    expect(vehicleAction).not.toHaveBeenCalled()
    vi.advanceTimersByTime(200)
    await flushPromises()
    expect(vehicleAction.mock.calls).toEqual([[{ system_id: 1, action: { kind: 'emergency_stop' } }]])
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    // Still held: it is sent once per press.
    vi.advanceTimersByTime(3000)
    await flushPromises()
    expect(vehicleAction).toHaveBeenCalledTimes(1)
    wrapper.unmount()
  })

  it.each(['pointerup', 'pointerleave', 'pointercancel'])(
    'sends no E-stop when the hold ends early (%s)',
    async (end) => {
      const wrapper = await mountWith(vehicle({ armed: true, class: 'copter' }))
      const button = wrapper.get('[data-testid="estop-button"]').element
      await hold(button, 1400)
      button.dispatchEvent(new PointerEvent(end, { bubbles: true }))
      vi.advanceTimersByTime(3000)
      await flushPromises()
      // A second short press starts from zero.
      await hold(button, 1400)
      expect(vehicleAction).not.toHaveBeenCalled()
      wrapper.unmount()
    },
  )

  it('labels the plane E-stop as a disarm that glides or falls', async () => {
    const wrapper = await mountWith(vehicle({ armed: true, class: 'plane' }))
    expect(wrapper.get('[data-testid="estop-button"]').text()).toContain('disarm – glide or fall')
    wrapper.unmount()
  })

  it('takes off from a dialog with the altitude and a hold, once armed', async () => {
    const wrapper = await mountWith(
      vehicle({ armed: true, class: 'copter', custom_mode: 4, mode_name: 'GUIDED' }),
    )
    await wrapper.get('[data-action="takeoff"]').trigger('click')
    await flushPromises()
    expect(vehicleAction).not.toHaveBeenCalled()
    const dialog = document.querySelector('[role="dialog"]')
    expect(dialog?.textContent).toContain('Takeoff altitude')
    await hold(dialog!.querySelector('[data-testid="action-go"]')!)
    expect(vehicleAction).toHaveBeenCalledWith({ system_id: 1, action: { kind: 'takeoff', alt_rel_m: 10 } })
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    wrapper.unmount()
  })

  it('draws every grid item in a same-size, left-aligned cell, with no dropdown', async () => {
    const wrapper = await mountWith(vehicle({ class: 'copter' }))
    const grid = wrapper.get('[data-testid="action-grid"]')
    expect(grid.classes()).toContain('auto-rows-fr')
    const cells = grid.findAll(':scope > [data-action]')
    expect(cells.map((c) => c.attributes('data-action'))).toEqual([
      'arm',
      'mode_list',
      'takeoff',
      'land',
      'rtl',
      'mode:LOITER',
      'mode:AUTO',
      'estop',
    ])
    for (const cell of cells) {
      const control = cell.element.tagName === 'BUTTON' ? cell : cell.find('button')
      if (cell.attributes('data-action') !== 'mode_list')
        expect(control.classes()).toContain('justify-start!')
    }
    expect(grid.find('input').exists()).toBe(false)
    expect(wrapper.find('[data-testid="action-menu"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('gives a rover its own grid: hold instead of takeoff and land', async () => {
    const wrapper = await mountWith(vehicle({ class: 'rover', mav_type: 10 }))
    expect(wrapper.find('[data-action="takeoff"]').exists()).toBe(false)
    expect(wrapper.find('[data-action="hold"]').exists()).toBe(true)
    expect(wrapper.find('[data-action="land"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('switches mode with a grid button and marks the active mode', async () => {
    const wrapper = await mountWith(vehicle({ class: 'copter', custom_mode: 5, mode_name: 'LOITER' }))
    expect(wrapper.get('[data-action="mode:LOITER"]').attributes('aria-pressed')).toBe('true')
    await wrapper.get('[data-action="mode:AUTO"]').trigger('click')
    await flushPromises()
    expect(vehicleAction).toHaveBeenCalledWith({ system_id: 1, action: { kind: 'set_mode', custom_mode: 3 } })
    wrapper.unmount()
  })

  it('starts the mission with a hold, only while armed and with a mission on the vehicle', async () => {
    const layout = { tiles: null, actions: ['start_mission'], actions_version: 1 }
    const withMission = (armed: boolean, total: number) =>
      vehicle({ armed, telemetry: telemetry({ mission: { seq: 0, total, age_ms: 0 } }) })
    const start = (w: Awaited<ReturnType<typeof mountWith>>) => w.get('[data-action="start_mission"]')
    const homeOnly = homeItem({ lat: 47.2, lon: 8.6 }, 230)

    let wrapper = await mountWith(withMission(false, 5), layout)
    expect(start(wrapper).attributes('disabled')).toBeDefined()
    wrapper.unmount()

    // MISSION_CURRENT.total excludes home: 1 is one item, enough to start.
    wrapper = await mountWith(withMission(true, 1), layout)
    expect(start(wrapper).attributes('disabled')).toBeUndefined()
    wrapper.unmount()

    // The list read from the vehicle wins: home alone is no mission.
    wrapper = await mountWith(withMission(true, 1), layout)
    usePlanStore().onVehicle = { systemId: 1, lists: { mission: [homeOnly] } }
    await flushPromises()
    expect(start(wrapper).attributes('disabled')).toBeDefined()
    wrapper.unmount()

    wrapper = await mountWith(withMission(true, 5), layout)
    expect(start(wrapper).attributes('disabled')).toBeUndefined()
    await hold(start(wrapper).element)
    expect(vehicleAction).toHaveBeenCalledWith({ system_id: 1, action: { kind: 'start_mission' } })
    wrapper.unmount()
  })

  it('lets the pilot take Arm, the mode list and the E-stop off the grid', async () => {
    const wrapper = await mountWith(vehicle({ class: 'copter', armed: true }), {
      tiles: null,
      actions: ['rtl', 'mode:GUIDED', 'not-a-real-action'],
      actions_version: 1,
    })
    const grid = wrapper
      .findAll('[data-testid="action-grid"] [data-action]')
      .map((e) => e.attributes('data-action'))
    expect(grid).toEqual(['rtl', 'mode:GUIDED'])
    expect(wrapper.find('[data-testid="arm-button"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="mode-select"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="estop-slot"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('puts Arm, the mode list and the E-stop back into a list saved before they were items', async () => {
    const wrapper = await mountWith(vehicle({ class: 'copter' }), {
      tiles: null,
      actions: ['rtl', 'land'],
      actions_version: 0,
    })
    const grid = wrapper
      .findAll('[data-testid="action-grid"] > [data-action]')
      .map((e) => e.attributes('data-action'))
    expect(grid).toEqual(['arm', 'mode_list', 'rtl', 'land', 'estop'])
    wrapper.unmount()
  })

  it('warns in the editor when the E-stop is taken off the grid', async () => {
    const wrapper = await mountWith(vehicle({ class: 'copter' }))
    await wrapper.get('[data-testid="customise-actions"]').trigger('click')
    await flushPromises()
    expect(document.querySelector('[data-warning="estop"]')).toBeNull()
    ;(document.querySelector('[data-shown="estop"] button[aria-label^="Remove"]') as HTMLElement).click()
    await flushPromises()
    expect(document.querySelector('[data-warning="estop"]')?.textContent).toContain('force disarm')
    expect(document.querySelector('[data-warning="arm"]')).toBeNull()
    wrapper.unmount()
  })

  it('reboots only while disarmed, after a confirmation', async () => {
    const armedWrapper = await mountWith(vehicle({ armed: true }))
    expect(armedWrapper.get('[data-testid="reboot-button"]').attributes('disabled')).toBeDefined()
    armedWrapper.unmount()

    const wrapper = await mountWith(vehicle({ armed: false }))
    await wrapper.get('[data-testid="reboot-button"]').trigger('click')
    await flushPromises()
    expect(vehicleAction).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain('Reboot the autopilot?')
    dialogButton('Reboot autopilot').click()
    await flushPromises()
    expect(vehicleAction).toHaveBeenCalledWith({ system_id: 1, action: { kind: 'reboot' } })
    wrapper.unmount()
  })

  it.each([true, false])('closes the arm dialog when the armed state changes (armed: %s)', async (armed) => {
    const wrapper = await mountWith(vehicle({ armed }))
    const show = async (now: boolean) => {
      useGcsStore().snapshot = { ...emptySnapshot(), links: [link()], vehicles: [vehicle({ armed: now })] }
      await flushPromises()
    }
    await wrapper.get('[data-testid="arm-button"]').trigger('click')
    await show(armed)
    expect(document.querySelector('[role="dialog"]')).not.toBeNull()
    await show(!armed)
    expect(document.querySelector('[role="dialog"]')).toBeNull()
    expect(vehicleAction).not.toHaveBeenCalled()
    wrapper.unmount()
  })

  describe('when another vehicle becomes active', () => {
    const LAYOUT = {
      tiles: null,
      actions: ['arm', 'takeoff', 'force_arm', 'start_mission', 'estop'],
      actions_version: 1,
    }
    /** Vehicle 2 is active until vehicle 1 takes its place; both stay connected. */
    const two = (armed: boolean) => vehicle({ system_id: 2, armed, class: 'copter' })
    async function joinOne() {
      const one = vehicle({ system_id: 1, armed: true, class: 'rover', mav_type: 10 })
      showFirstActive([one, ...useGcsStore().snapshot.vehicles])
      await flushPromises()
    }
    const dialog = () => document.querySelector('[role="dialog"]')

    it.each([
      ['[data-testid="arm-button"]', false],
      ['[data-testid="arm-button"]', true],
      ['[data-testid="reboot-button"]', false],
      ['[data-action="force_arm"]', false],
      ['[data-action="takeoff"]', true],
    ])('closes the dialog of %s (armed: %s) and sends nothing', async (button, armed) => {
      const wrapper = await mountWith(two(armed), LAYOUT)
      await wrapper.get(button).trigger('click')
      await flushPromises()
      expect(dialog()).not.toBeNull()
      await joinOne()
      expect(dialog()).toBeNull()
      expect(vehicleAction).not.toHaveBeenCalled()
      wrapper.unmount()
    })

    it('keeps the E-stop on the vehicle whose button was pressed, when another one takes over during the hold', async () => {
      const wrapper = await mountWith(two(true), LAYOUT)
      await hold(wrapper.get('[data-testid="estop-button"]').element, 800)
      await joinOne()
      expect(vehicleAction).not.toHaveBeenCalled()
      vi.advanceTimersByTime(900)
      await flushPromises()
      expect(vehicleAction.mock.calls).toEqual([[{ system_id: 2, action: { kind: 'emergency_stop' } }]])
      wrapper.unmount()
    })

    it('starts a half-done mission-start hold over', async () => {
      const wrapper = await mountWith(two(true), LAYOUT)
      await hold(wrapper.get('[data-action="start_mission"]').element, 800)
      // The same family, so the button itself stays on the grid.
      showFirstActive([vehicle({ system_id: 1, armed: true, class: 'copter' }), two(true)])
      await flushPromises()
      vi.advanceTimersByTime(2000)
      await flushPromises()
      expect(vehicleAction).not.toHaveBeenCalled()
      wrapper.unmount()
    })
  })
})
