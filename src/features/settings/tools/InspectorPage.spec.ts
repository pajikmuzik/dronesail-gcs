import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import type {
  InspectedDetail,
  InspectedMessage,
  InspectedSource,
  InspectorSnapshot,
  MessageKey,
} from '@/services/inspectorApi'
import { mountWithApp } from '@/test/utils'
import { useToastStore } from '@/ui'
import InspectorPage from './InspectorPage.vue'

let push: (snapshot: InspectorSnapshot) => void = () => {}
const close = vi.fn<() => Promise<void>>()
const openInspector = vi.fn<(onSnapshot: (s: InspectorSnapshot) => void) => Promise<() => Promise<void>>>()
const inspectMessage = vi.fn<(key: MessageKey | null) => Promise<void>>()
const clearInspector = vi.fn<() => Promise<void>>()
vi.mock('@/services/inspectorApi', () => ({
  openInspector: (onSnapshot: (s: InspectorSnapshot) => void) => openInspector(onSnapshot),
  inspectMessage: (key: MessageKey | null) => inspectMessage(key),
  clearInspector: () => clearInspector(),
}))

const message = (message_id: number, name: string | null, patch: Partial<InspectedMessage> = {}) => ({
  message_id,
  name,
  count: 10,
  rate_hz: 1,
  age_ms: 300,
  stopped: false,
  ...patch,
})
const vehicle: InspectedSource = {
  direction: 'received',
  link_id: 1,
  link_name: 'TCP',
  system_id: 1,
  component_id: 1,
  component: 'MAV_COMP_ID_AUTOPILOT1',
  mav_type: 'MAV_TYPE_QUADROTOR',
  autopilot: 'MAV_AUTOPILOT_ARDUPILOTMEGA',
  messages: [
    message(30, 'ATTITUDE', { rate_hz: 9.96, count: 1234 }),
    message(0, 'HEARTBEAT'),
    message(24, 'GPS_RAW_INT', { rate_hz: null, age_ms: 12_340, stopped: true }),
    message(60_001, null, { rate_hz: null }),
  ],
}
const camera: InspectedSource = {
  ...vehicle,
  component_id: 100,
  component: 'MAV_COMP_ID_CAMERA',
  mav_type: 'MAV_TYPE_CAMERA',
  autopilot: 'MAV_AUTOPILOT_INVALID',
  messages: [message(0, 'HEARTBEAT')],
}
const gcs: InspectedSource = {
  ...vehicle,
  direction: 'sent',
  system_id: 255,
  component_id: 190,
  component: 'MAV_COMP_ID_MISSIONPLANNER',
  mav_type: 'MAV_TYPE_GCS',
  autopilot: 'MAV_AUTOPILOT_INVALID',
  messages: [message(76, 'COMMAND_LONG')],
}
const HEARTBEAT: MessageKey = {
  direction: 'received',
  link_id: 1,
  system_id: 1,
  component_id: 1,
  message_id: 0,
}
const heartbeat = (mode: string, key = HEARTBEAT): InspectedDetail => ({
  key,
  payload_bytes: 9,
  fields: [
    { name: 'custom_mode', value: { kind: 'number', text: mode } },
    { name: 'mavtype', value: { kind: 'enum', name: 'MAV_TYPE_QUADROTOR' } },
    {
      name: 'base_mode',
      value: { kind: 'flags', hex: '0x81', names: ['FLAG_ARMED', 'FLAG_CUSTOM'] },
    },
    { name: 'voltages', value: { kind: 'list', items: ['4100', '4090', '0', '0', '65535'] } },
  ],
})

const mounted: VueWrapper[] = []
async function mountPage() {
  const wrapper = mountWithApp(InspectorPage, { attachTo: document.body })
  mounted.push(wrapper)
  await flushPromises()
  return wrapper
}
async function send(sources: InspectedSource[], detail: InspectedDetail | null = null) {
  push({ sources, detail })
  await flushPromises()
}
const row = (w: VueWrapper, id: number) => w.get(`[data-testid="inspector-message-${id}"]`)
const sourceButton = (w: VueWrapper, id: string) => w.get(`[data-testid="inspector-source-${id}"]`)
const field = (w: VueWrapper, name: string) => w.get(`[data-field="${name}"] dd`)

beforeEach(() => {
  openInspector.mockReset()
  openInspector.mockImplementation((onSnapshot) => {
    push = onSnapshot
    return Promise.resolve(close)
  })
  for (const f of [close, inspectMessage, clearInspector]) f.mockReset().mockResolvedValue()
})
afterEach(() => {
  while (mounted.length) mounted.pop()?.unmount()
})

describe('InspectorPage', () => {
  it('starts on the vehicle and lists what each source sends', async () => {
    const w = await mountPage()
    expect(w.text()).toContain('No messages yet')
    await send([camera, vehicle, gcs])
    expect(sourceButton(w, 'received:1:1:1').attributes('aria-checked')).toBe('true')
    expect(sourceButton(w, 'received:1:1:1').text()).toBe('1:1 AUTOPILOT1QUADROTOR, ARDUPILOTMEGATCP')
    // Its own component name would be wrong for this GCS.
    expect(sourceButton(w, 'sent:1:255:190').text()).toContain('255:190 This GCS')
    expect(row(w, 30).text()).toContain('1234')
    expect(row(w, 30).get('[data-testid="inspector-rate"]').text()).toBe('10.0')
    await sourceButton(w, 'sent:1:255:190').trigger('click')
    expect(w.findAll('[data-testid^="inspector-message-"]')).toHaveLength(1)
  })

  it('goes to the vehicle once it is heard, unless the pilot has chosen', async () => {
    const w = await mountPage()
    await send([gcs])
    expect(sourceButton(w, 'sent:1:255:190').attributes('aria-checked')).toBe('true')
    await send([vehicle, gcs])
    expect(sourceButton(w, 'received:1:1:1').attributes('aria-checked')).toBe('true')

    const w2 = await mountPage()
    await send([camera])
    await row(w2, 0).trigger('click')
    await send([vehicle, camera])
    expect(sourceButton(w2, 'received:1:1:100').attributes('aria-checked')).toBe('true')
  })

  it('marks a stopped message, and shows no rate for it or for a single one', async () => {
    const w = await mountPage()
    await send([vehicle])
    expect(row(w, 24).get('[data-testid="inspector-rate"]').text()).toBe('—')
    expect(row(w, 24).get('[data-testid="inspector-age"]').text()).toBe('12.3 s')
    expect(row(w, 24).get('[data-testid="inspector-age"]').classes()).toContain('text-warn')
    expect(row(w, 60_001).text()).toContain('Unknown message')
    expect(row(w, 60_001).get('[data-testid="inspector-age"]').classes()).not.toContain('text-warn')
  })

  it('finds messages by name or number', async () => {
    const w = await mountPage()
    await send([vehicle])
    const search = w.get('[data-testid="inspector-search"] input')
    const found = () => w.findAll('[data-testid^="inspector-message-"]').map((r) => r.text().slice(0, 9))
    await search.setValue(' heart')
    expect(found()).toEqual(['HEARTBEAT'])
    await search.setValue('24')
    expect(found()).toEqual(['GPS_RAW_I'])
    await search.setValue('nope')
    expect(w.text()).toContain('No message matches')
  })

  it('shows the fields of the picked message, and never those of another', async () => {
    const w = await mountPage()
    await send([vehicle, camera])
    await row(w, 0).trigger('click')
    expect(inspectMessage).toHaveBeenLastCalledWith(HEARTBEAT)
    expect(w.text()).toContain('Waiting for the next one')
    await send([vehicle, camera], heartbeat('5'))
    expect(field(w, 'custom_mode').text()).toBe('5')
    expect(field(w, 'mavtype').text()).toBe('MAV_TYPE_QUADROTOR')
    expect(field(w, 'base_mode').text()).toBe('0x81FLAG_ARMEDFLAG_CUSTOM')
    expect(field(w, 'voltages').get('summary').text()).toBe('5 values4100, 4090, 0, 0, …')
    // The camera's heartbeat: a late answer for the vehicle's is not shown.
    await sourceButton(w, 'received:1:1:100').trigger('click')
    expect(inspectMessage).toHaveBeenLastCalledWith({ ...HEARTBEAT, component_id: 100 })
    await send([vehicle, camera], heartbeat('5'))
    expect(w.find('[data-field]').exists()).toBe(false)
    await send([vehicle, camera], heartbeat('9', { ...HEARTBEAT, component_id: 100 }))
    expect(field(w, 'custom_mode').text()).toBe('9')
  })

  it('keeps an opened list open while the values go on', async () => {
    const w = await mountPage()
    await send([vehicle])
    await row(w, 0).trigger('click')
    await send([vehicle], heartbeat('5'))
    const details = field(w, 'voltages').get('details').element
    details.open = true
    await send([vehicle], heartbeat('6'))
    expect(field(w, 'custom_mode').text()).toBe('6')
    expect(field(w, 'voltages').get('details').element).toBe(details)
    expect(details.open).toBe(true)
  })

  it('says so when a message cannot be read', async () => {
    const w = await mountPage()
    await send([vehicle])
    await row(w, 60_001).trigger('click')
    await send([vehicle], { key: { ...HEARTBEAT, message_id: 60_001 }, fields: null, payload_bytes: 17 })
    expect(w.get('[data-testid="inspector-detail"]').text()).toContain('17 bytes')
  })

  it('stands still while paused, but still shows a message picked then', async () => {
    const w = await mountPage()
    await send([vehicle], null)
    await w.get('[data-testid="inspector-pause"]').trigger('click')
    expect(w.get('[data-testid="inspector-state"]').text()).toContain('Paused')
    expect(w.get<HTMLButtonElement>('[data-testid="inspector-clear"]').element.disabled).toBe(true)
    const faster = { ...vehicle, messages: [message(30, 'ATTITUDE', { count: 9999 })] }
    await send([faster])
    expect(row(w, 30).text()).toContain('1234')
    await row(w, 0).trigger('click')
    await send([vehicle], heartbeat('5'))
    await send([vehicle], heartbeat('6'))
    expect(field(w, 'custom_mode').text()).toBe('5')
    await w.get('[data-testid="inspector-pause"]').trigger('click')
    await send([faster], heartbeat('7'))
    expect(row(w, 30).text()).toContain('9999')
    expect(field(w, 'custom_mode').text()).toBe('7')
  })

  it('clears the counts and keeps the choices', async () => {
    const w = await mountPage()
    await send([camera, vehicle])
    await sourceButton(w, 'received:1:1:100').trigger('click')
    await w.get('[data-testid="inspector-clear"]').trigger('click')
    expect(clearInspector).toHaveBeenCalledOnce()
    await send([])
    expect(w.text()).toContain('No messages yet')
    await send([vehicle])
    expect(w.text()).toContain('Nothing heard from the picked source yet')
    await send([vehicle, camera])
    expect(sourceButton(w, 'received:1:1:100').attributes('aria-checked')).toBe('true')
  })

  it('keeps the name of the picked message while it is not listed', async () => {
    const w = await mountPage()
    await send([vehicle])
    await row(w, 0).trigger('click')
    await send([])
    expect(w.get('[data-testid="inspector-detail"] h2').text()).toBe('HEARTBEAT')
  })

  it('stays usable when a pick is refused', async () => {
    inspectMessage.mockRejectedValue(new Error('no answer'))
    const w = await mountPage()
    await send([vehicle])
    await row(w, 0).trigger('click')
    await flushPromises()
    expect(w.find('[data-testid="inspector"]').exists()).toBe(true)
    expect(useToastStore().items.at(-1)?.description).toContain('no answer')
  })

  it('moves through the messages with the arrow keys', async () => {
    const w = await mountPage()
    await send([vehicle])
    await row(w, 30).trigger('click')
    await row(w, 30).trigger('keydown', { key: 'ArrowDown' })
    expect(row(w, 0).attributes('aria-checked')).toBe('true')
    expect(document.activeElement).toBe(row(w, 0).element)
    expect(w.findAll('[data-testid="inspector-messages"] [tabindex="0"]')).toHaveLength(1)
  })

  it('stops watching when the page is left, also before the core has answered', async () => {
    const w = await mountPage()
    w.unmount()
    mounted.pop()
    expect(close).toHaveBeenCalledOnce()

    let answer: (stop: () => Promise<void>) => void = () => {}
    openInspector.mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    const quick = await mountPage()
    quick.unmount()
    mounted.pop()
    expect(close).toHaveBeenCalledOnce()
    answer(close)
    await flushPromises()
    expect(close).toHaveBeenCalledTimes(2)
  })

  it('says why when it cannot start', async () => {
    openInspector.mockRejectedValue(new Error('the GCS core is not running'))
    const w = await mountPage()
    expect(w.text()).toContain("The inspector couldn't start")
  })
})
