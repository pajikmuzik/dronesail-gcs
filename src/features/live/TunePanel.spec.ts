import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import { defineComponent, h } from 'vue'
import { emptySnapshot, type VehicleInfo } from '@/services/gcsApi'
import type { ParamList, ParamResult } from '@/services/paramsApi'
import { useGcsStore } from '@/stores/gcs'
import { useMessagesStore } from '@/stores/messages'
import { useParamsStore } from '@/stores/params'
import { useTuneStore } from '@/stores/tune'
import TuneCompareCard from '@/features/settings/first-setup/TuneCompareCard.vue'
import { link, telemetry, tuneMessage, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'
import TunePanel from './TunePanel.vue'

const download = vi.fn<(id: number) => Promise<ParamResult>>()
vi.mock('@/services/paramsApi', async (original) => ({
  ...(await original<typeof import('@/services/paramsApi')>()),
  paramsDownload: (id: number) => download(id),
}))

const NOW = 1_000_000
const GAINS = { ATC_RAT_RLL_P: 0.135, ATC_RAT_PIT_P: 0.135, ATC_RAT_YAW_P: 0.18 }
const ON = {
  QUIK_ENABLE: 1,
  QUIK_RC_FUNC: 300,
  QUIK_OPTIONS: 0,
  QUIK_AUTO_SAVE: 0,
  RC8_OPTION: 300,
  ...GAINS,
}

const list = (values: Record<string, number>): ParamList => ({
  system_id: 1,
  params: Object.entries(values).map(([name, value], index) => ({
    name,
    value,
    param_type: 'float',
    index,
    default_value: null,
  })),
  source: 'ftp',
  has_defaults: false,
  revision: 0,
  duration_ms: 10,
})
const rc = (us: number, age_ms = 0) => ({
  channels_us: [1500, 1500, 1000, 1500, 1000, 1000, 1000, us],
  rssi_pct: 90,
  maybe_old: false,
  age_ms,
})
function fly(us = 1500, patch: Partial<VehicleInfo> = {}, age = 0) {
  useGcsStore().snapshot = {
    ...emptySnapshot(),
    links: [link()],
    vehicles: [
      vehicle({ armed: true, param_revision: 0, telemetry: telemetry({ rc: rc(us, age) }), ...patch }),
    ],
  }
}
let wrappers: VueWrapper[] = []
/** Both parts at once: they share one store, as in the app. */
const Both = defineComponent(() => () => [h(TunePanel), h(TuneCompareCard)])
function open() {
  const wrapper = mountWithApp(Both)
  wrappers.push(wrapper)
  return wrapper
}
async function start(values: Record<string, number> | null = ON) {
  const wrapper = open()
  useParamsStore().list = values && list(values)
  fly()
  await flushPromises()
  return wrapper
}
let at = NOW
async function say(...texts: string[]) {
  for (const text of texts) useMessagesStore().ingest([tuneMessage(text, (at += 1))])
  await flushPromises()
}
const id = (name: string) => `[data-testid="${name}"]`
const state = (w: VueWrapper) => w.get(id('tune-state')).attributes('data-state')

beforeEach(() => {
  at = NOW
  vi.useFakeTimers({ now: NOW, toFake: ['Date', 'setInterval', 'clearInterval'] })
  download.mockReset()
  download.mockResolvedValue({ outcome: 'done', list: list(ON) })
})
afterEach(() => {
  wrappers.forEach((w) => w.unmount())
  wrappers = []
  vi.useRealTimers()
})

describe('TunePanel', () => {
  it('shows only while QuickTune is on', async () => {
    const w = await start({ ...ON, QUIK_ENABLE: 0 })
    expect(w.find(id('tune-panel')).exists()).toBe(false)
    useParamsStore().list = list(ON)
    await flushPromises()
    expect(state(w)).toBe('none')
    expect(w.get(id('tune-age')).text()).toBe('No message yet')
    fly(1500, { class: 'plane' })
    await flushPromises()
    expect(w.find(id('tune-panel')).exists()).toBe(false)
  })

  it('says where the switch is and what it does there', async () => {
    const w = await start()
    expect(w.get(id('tune-switch')).text()).toBe('Middle')
    expect(w.get(id('tune-effect')).text()).toBe('Tunes, only while flying')
    fly(2000)
    await flushPromises()
    expect(w.get(id('tune-effect')).text()).toBe('Saves the new gains')
    fly(2000, {}, 60_000)
    await flushPromises()
    expect(w.get(id('tune-switch')).text()).toBe('—')
    expect(w.get(id('tune-effect')).text()).toBe('No radio signal')
  })

  it('follows the tune and ages its last message', async () => {
    const w = await start()
    await say('Tuning: starting tune', 'Starting PIT tune')
    expect(w.get(id('tune-state')).text()).toBe('Tuning Pitch')
    vi.advanceTimersByTime(13_000)
    await flushPromises()
    expect(w.get(id('tune-age')).text()).toBe('12 s ago')
    await say('Tuning: DONE')
    expect(w.get(id('tune-text')).text()).toContain('Save before you land')
    fly(1000, { armed: false })
    await flushPromises()
    expect(state(w)).toBe('unconfirmed')
    await say('Tuning: reverted')
    expect(state(w)).toBe('reverted')
  })

  it('goes by the messages when the parameters are not read, and reads them on the ground only', async () => {
    const w = await start(null)
    expect(w.find(id('tune-panel')).exists()).toBe(false)
    fly(1500, { param_revision: null })
    await say('Tuning: starting tune')
    expect(w.get(id('tune-effect')).text()).toBe('Parameters not read')
    expect(download).not.toHaveBeenCalled()
    fly(1500, { param_revision: null, armed: false })
    await flushPromises()
    expect(download).toHaveBeenCalled()
  })

  it('stays "Not confirmed" when the drone is armed again, and keeps the gains from before', async () => {
    const w = await start()
    await say('Tuning: starting tune', 'Tuning: DONE')
    fly(1000, { armed: false, stale: true })
    await flushPromises()
    useParamsStore().list = list({ ...ON, ATC_RAT_RLL_P: 0.21 })
    fly(1000)
    await flushPromises()
    expect(state(w)).toBe('unconfirmed')
    fly(1000, { armed: false, stale: true })
    await flushPromises()
    expect(useTuneStore().result?.before?.get('ATC_RAT_RLL_P')).toBe(0.135)
  })

  it('does not show what another drone with the same system id said', async () => {
    const w = await start()
    await say('Tuning: starting tune')
    expect(state(w)).toBe('tuning')
    fly(1000, { armed: false, stale: true, unique_id: '02cd' })
    await flushPromises()
    expect(useTuneStore().tune).toBeNull()
    expect(useTuneStore().result).toBeNull()
    await say('Quicktune for multicopter loaded')
    expect(state(w)).toBe('ready')
  })

  it('reads the parameters once the drone has started, and again after it restarted', async () => {
    await start(null)
    fly(1000, { armed: false, starting: true, param_revision: null })
    await say('Quicktune for multicopter loaded')
    expect(download).not.toHaveBeenCalled()
    fly(1000, { armed: false, param_revision: null })
    await flushPromises()
    expect(download).toHaveBeenCalledTimes(1)
  })
})

describe('TuneCompareCard', () => {
  const tuned = { ...ON, ATC_RAT_RLL_P: 0.21 }

  it('compares the gains read after the landing with those from before', async () => {
    const card = await start()
    await say('Tuning: starting tune')
    await say('Tuning: DONE', 'Tuning: saved')
    // The drone reports each gain as it saves it.
    useParamsStore().list = list(tuned)
    await flushPromises()
    expect(card.get(id('tune-verdict')).attributes('data-state')).toBe('unread')
    expect(download).not.toHaveBeenCalled()

    download.mockResolvedValue({ outcome: 'done', list: list(tuned) })
    fly(1000, { armed: false })
    await flushPromises()
    expect(download).toHaveBeenCalledTimes(1)
    expect(card.get(id('tune-verdict')).attributes('data-state')).toBe('changed')
    expect(card.get(id('gain-ATC_RAT_RLL_P')).text()).toBe('0.135 → 0.21')
    expect(card.get(id('gain-ATC_RAT_PIT_P')).text()).toBe('0.135 → 0.135')
    expect(card.get(id('gain-ATC_RAT_RLL_D')).text()).toBe('— → —')
  })

  it('stays away after a tune that was put back, also when that news comes after the landing', async () => {
    const card = await start()
    await say('Tuning: starting tune')
    fly(1000, { armed: false, stale: true })
    await flushPromises()
    expect(card.find(id('tune-compare')).exists()).toBe(true)
    await say('Tuning: reverted')
    expect(card.find(id('tune-compare')).exists()).toBe(false)
  })

  it('keeps the gains from before when "saved" comes after the landing', async () => {
    await start()
    await say('Tuning: starting tune')
    fly(1000, { armed: false, stale: true })
    await say('Tuning: saved')
    const result = useTuneStore().result
    expect(result?.saved).toBe(true)
    expect(result?.before?.get('ATC_RAT_RLL_P')).toBe(0.135)
  })

  it('belongs to one flight controller, and says when it does not know the gains from before', async () => {
    const card = await start()
    await say('Tuning: saved')
    fly(1000, { armed: false })
    await flushPromises()
    expect(card.get(id('tune-verdict')).attributes('data-state')).toBe('noBefore')
    fly(1000, { armed: false, unique_id: '02cd' })
    await flushPromises()
    expect(card.find(id('tune-compare')).exists()).toBe(false)
  })

  it('takes the gains from before the first of two tunes that were not read in between', async () => {
    await start()
    await say('Tuning: starting tune', 'Tuning: saved')
    // One of the reported gains got lost, so the list is not to be trusted.
    useParamsStore().list = list({ ...ON, ATC_RAT_RLL_P: 0.21 })
    await say('Tuning: starting tune', 'Tuning: saved')
    expect(useTuneStore().result?.before?.get('ATC_RAT_RLL_P')).toBe(0.135)
  })

  it('keeps the saved tune when the next one turns out to be put back', async () => {
    await start()
    await say('Tuning: starting tune', 'Tuning: saved', 'Tuning: starting tune')
    fly(1000, { armed: false, stale: true })
    await flushPromises()
    expect(useTuneStore().result?.saved).toBe(false)
    await say('Tuning: reverted')
    expect(useTuneStore().result?.saved).toBe(true)
  })

  it('keeps an unconfirmed tune when the drone starts again', async () => {
    await start()
    await say('Tuning: starting tune')
    fly(1000, { armed: false, stale: true })
    await say('Quicktune for multicopter loaded')
    expect(useTuneStore().result?.saved).toBe(false)
  })

  it('does not know the gains from before when it did not hear the tune begin', async () => {
    await start()
    await say('RLL_P 0.1662 sr:0.15', 'Tuning: saved')
    expect(useTuneStore().result?.before).toBeNull()
  })
})
