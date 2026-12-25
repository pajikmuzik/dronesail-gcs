import { describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import { mountWithApp } from '@/test/utils'
import ConnectForm from './ConnectForm.vue'

describe('ConnectForm', () => {
  it('shows one link type at a time and keeps the others out of reach', async () => {
    const wrapper = mountWithApp(ConnectForm)
    const panel = (type: string) => wrapper.get(`[data-testid="fields-${type}"]`)
    expect(panel('tcp').classes()).not.toContain('invisible')
    expect(panel('tcp').attributes('inert')).toBeUndefined()
    for (const hidden of ['serial', 'udp', 'sitl']) {
      expect(panel(hidden).classes()).toContain('invisible')
      expect(panel(hidden).attributes()).toHaveProperty('inert')
    }
  })

  // jsdom has no layout: a plain grid would grow with the longest hidden hint
  // (the simulator's folder) and push the baud rate out of the first-run guide.
  it('keeps the fields as wide as the form, whatever a hidden type holds', () => {
    const wrapper = mountWithApp(ConnectForm)
    expect(wrapper.get('[data-testid="link-fields"]').classes()).toContain('grid-cols-1')
  })

  it('opens a TCP link with the entered host and port', async () => {
    const wrapper = mountWithApp(ConnectForm)
    const gcs = useGcsStore()
    const openLink = vi.spyOn(gcs, 'openLink').mockResolvedValue(true)
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(openLink).toHaveBeenCalledWith(
      { config: { kind: 'tcp', host: '127.0.0.1', port: 5760 }, stream_profile: 'normal', name: null },
      'tcp',
    )
  })

  it('starts on the type of the last connection', async () => {
    const wrapper = mountWithApp(ConnectForm)
    const shown = () =>
      ['serial', 'udp', 'tcp', 'sitl'].filter(
        (type) => !wrapper.get(`[data-testid="fields-${type}"]`).classes().includes('invisible'),
      )
    expect(shown()).toEqual(['tcp'])
    const settings = useSettingsStore()
    for (const type of ['serial', 'udp', 'sitl'] as const) {
      settings.settings = { ...settings.settings, last_link_type: type }
      await flushPromises()
      expect(shown()).toEqual([type])
    }
  })

  it('keeps the type the first-run guide asks for', () => {
    const wrapper = mountWithApp(ConnectForm, { props: { type: 'serial' } })
    expect(wrapper.get('[data-testid="fields-serial"]').classes()).not.toContain('invisible')
  })

  it('asks for low-bandwidth telemetry when the switch is on', async () => {
    const wrapper = mountWithApp(ConnectForm)
    const gcs = useGcsStore()
    const openLink = vi.spyOn(gcs, 'openLink').mockResolvedValue(true)
    const lowBandwidth = wrapper.findAll('label').find((l) => l.text().startsWith('Low-bandwidth'))!
    await wrapper.get(`#${lowBandwidth.attributes('for')}`).trigger('click')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(openLink.mock.calls[0]?.[0].stream_profile).toBe('low_bandwidth')
  })

  it('cannot connect without a port', async () => {
    const wrapper = mountWithApp(ConnectForm)
    // The TCP port field (the second input of the TCP panel, after the host).
    const port = wrapper.get('[data-testid="fields-tcp"]').findAll('input')[1]!
    await port.setValue('')
    await port.trigger('blur')
    await flushPromises()
    const connect = wrapper.findAll('button[type="submit"]')[0]
    expect(connect?.attributes('disabled')).toBeDefined()
  })

  it('starts a simulator of the chosen vehicle instead of opening a link', async () => {
    const wrapper = mountWithApp(ConnectForm)
    const gcs = useGcsStore()
    gcs.sitl = { ardupilot_dir: '/ap', available: ['copter', 'plane'], running: [], last_exit: null }
    const startSitl = vi.spyOn(gcs, 'startSitl').mockResolvedValue(true)
    const openLink = vi.spyOn(gcs, 'openLink').mockResolvedValue(true)
    await wrapper
      .findAll('button')
      .find((b) => b.text() === 'SITL')!
      .trigger('click')
    const submit = wrapper.get('button[type="submit"]')
    expect(submit.text()).toBe('Start SITL')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(startSitl).toHaveBeenCalledWith({ vehicle: 'copter', wipe_params: false })
    expect(openLink).not.toHaveBeenCalled()
  })

  it('cannot start a simulator when no SITL build is found', async () => {
    const wrapper = mountWithApp(ConnectForm)
    await wrapper
      .findAll('button')
      .find((b) => b.text() === 'SITL')!
      .trigger('click')
    expect(wrapper.get('button[type="submit"]').attributes('disabled')).toBeDefined()
    expect(wrapper.get('[data-testid="fields-sitl"]').text()).toContain('No ArduPilot SITL build found')
  })
})
