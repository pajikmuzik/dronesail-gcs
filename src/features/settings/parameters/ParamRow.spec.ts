import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, type VueWrapper } from '@vue/test-utils'
import type { Param, ParamMeta } from '@/services/paramsApi'
import { mountWithApp } from '@/test/utils'
import ParamRow from './ParamRow.vue'

const rtl: Param = { name: 'RTL_ALT_M', value: 15, param_type: 'float', index: 3, default_value: 15 }
const meta = (patch: Partial<ParamMeta> = {}): ParamMeta => ({
  name: 'RTL_ALT_M',
  display_name: 'RTL Altitude',
  description: 'The altitude the vehicle returns at.',
  units: 'm',
  unit_text: 'meters',
  min: 0,
  max: 300,
  increment: 1,
  options: [],
  bits: [],
  reboot_required: false,
  read_only: false,
  advanced: false,
  ...patch,
})
const trainer: Param = { name: 'ACRO_TRAINER', value: 2, param_type: 'int8', index: 4, default_value: 2 }
const trainerMeta = meta({
  name: 'ACRO_TRAINER',
  units: null,
  min: null,
  max: null,
  options: [
    { value: 0, label: 'Disabled' },
    { value: 1, label: 'Leveling' },
    { value: 2, label: 'Leveling and Limited' },
  ],
})

/** Every row mounted by a test, unmounted after it so no late update hits a cleared page. */
const mounted: VueWrapper[] = []

/** Mounts a row the way the table drives it: drafts go back in as props. */
function mountRow(opts: { param?: Param; meta?: ParamMeta; armed?: boolean } = {}) {
  let wrapper: VueWrapper | null = null
  wrapper = mountWithApp(ParamRow, {
    attachTo: document.body,
    props: {
      param: opts.param ?? rtl,
      meta: opts.meta ?? meta(),
      draft: undefined,
      failed: false,
      armed: opts.armed ?? false,
      writing: false,
      locked: false,
      favourite: false,
      fileValue: undefined,
      showFile: false,
      hasDefaults: true,
      onDraft: (text: string | null) => void wrapper?.setProps({ draft: text ?? undefined }),
    },
  })
  mounted.push(wrapper)
  return wrapper
}

async function type(wrapper: VueWrapper, text: string) {
  const field = wrapper.get<HTMLInputElement>('[data-testid="param-value"]')
  field.element.focus()
  await field.setValue(text)
  await flushPromises()
}

describe('ParamRow', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
  })
  afterEach(() => {
    mounted.splice(0).forEach((w) => w.unmount())
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('shows the value and the description, with no write control', () => {
    const wrapper = mountRow()
    expect(wrapper.get<HTMLInputElement>('[data-testid="param-value"]').element.value).toBe('15')
    expect(wrapper.text()).toContain('The altitude the vehicle returns at.')
    expect(wrapper.find('[data-testid="param-write"]').exists()).toBe(false)
  })

  it('writes a disarmed edit on Enter or when the field is left, not while typing', async () => {
    const wrapper = mountRow()
    await type(wrapper, '25')
    expect(wrapper.text()).toContain('15 m')
    expect(wrapper.text()).toContain('25 m')
    expect(wrapper.emitted('write')).toBeUndefined()
    expect(wrapper.find('[data-testid="param-write"]').exists()).toBe(false)
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('write')).toEqual([[25, false]])

    const other = mountRow()
    await type(other, '30')
    await other.get('[data-testid="param-value"]').trigger('blur')
    await flushPromises()
    expect(other.emitted('write')).toEqual([[30, false]])
  })

  it('does not write when the window, not the field, loses focus', async () => {
    const wrapper = mountRow()
    await type(wrapper, '25')
    const hasFocus = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
    await wrapper.get('[data-testid="param-value"]').trigger('blur')
    await flushPromises()
    hasFocus.mockRestore()
    expect(wrapper.emitted('write')).toBeUndefined()
  })

  it('keeps a warned edit for Write, and moves there on Enter', async () => {
    const wrapper = mountRow()
    await type(wrapper, '400')
    expect(wrapper.text()).toContain('Outside the documented range, 0 to 300.')
    await wrapper.get('[data-testid="param-value"]').trigger('blur')
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('write')).toBeUndefined()
    expect(document.activeElement).toBe(wrapper.get('[data-testid="param-write"]').element)
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    expect(wrapper.emitted('write')).toEqual([[400, false]])
  })

  it('never writes values the type cannot hold', async () => {
    const wrapper = mountRow({ param: { ...rtl, param_type: 'int8' } })
    await type(wrapper, '2.5')
    expect(wrapper.text()).toContain('Whole numbers only.')
    await type(wrapper, '200')
    expect(wrapper.text()).toContain('Must be between -128 and 127.')
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await wrapper.get('[data-testid="param-value"]').trigger('blur')
    await flushPromises()
    expect(wrapper.emitted('write')).toBeUndefined()
  })

  it('needs a 1.5 s hold while armed', async () => {
    const wrapper = mountRow({ armed: true })
    await type(wrapper, '25')
    expect(wrapper.text()).toContain('Armed: hold to write')
    expect(wrapper.find('[data-testid="param-write"]').exists()).toBe(false)
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await wrapper.get('[data-testid="param-value"]').trigger('blur')
    await flushPromises()
    expect(wrapper.emitted('write')).toBeUndefined()
    const hold = wrapper.get('[data-testid="param-write-hold"]')
    await hold.trigger('pointerdown')
    vi.advanceTimersByTime(1000)
    await hold.trigger('pointerup')
    expect(wrapper.emitted('write')).toBeUndefined()
    await hold.trigger('pointerdown')
    vi.advanceTimersByTime(1600)
    await flushPromises()
    expect(wrapper.emitted('write')).toEqual([[25, true]])
  })

  it('undoes the draft on Escape', async () => {
    const wrapper = mountRow()
    await type(wrapper, '25')
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Escape' })
    await flushPromises()
    expect(wrapper.emitted('draft')?.at(-1)).toEqual([null])
    expect(wrapper.get<HTMLInputElement>('[data-testid="param-value"]').element.value).toBe('15')
    expect(wrapper.emitted('write')).toBeUndefined()
  })

  it('takes an option by its number or enough of its name', async () => {
    const wrapper = mountRow({ param: trainer, meta: trainerMeta })
    expect(wrapper.get<HTMLInputElement>('[data-testid="param-value"]').element.value).toBe(
      '2: Leveling and Limited',
    )
    await type(wrapper, 'lev')
    expect(wrapper.text()).toContain('Pick one of 2 options')
    expect(wrapper.find('[data-testid="param-write"]').exists()).toBe(false)
    expect(wrapper.emitted('write')).toBeUndefined()
    await type(wrapper, 'disa')
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('write')).toEqual([[0, false]])
  })

  it('writes an option picked from the list and closes the list when focus leaves', async () => {
    const wrapper = mountRow({ param: trainer, meta: trainerMeta })
    const field = wrapper.get('[data-testid="param-value"]')
    await field.trigger('keydown', { key: 'ArrowDown' })
    await flushPromises()
    const options = document.querySelectorAll<HTMLElement>('[data-testid="param-option"]')
    expect(options).toHaveLength(3)
    options[1]?.click()
    await flushPromises()
    expect(wrapper.emitted('write')).toEqual([[1, false]])
    expect(document.querySelector('[data-testid="param-option"]')).toBeNull()

    await field.trigger('keydown', { key: 'ArrowDown' })
    await flushPromises()
    expect(document.querySelector('[data-testid="param-option"]')).not.toBeNull()
    await field.trigger('blur')
    await flushPromises()
    expect(document.querySelector('[data-testid="param-option"]')).toBeNull()
  })

  it('offers Write for a clean draft left unwritten, e.g. after disarming', async () => {
    const wrapper = mountRow({ armed: true })
    await type(wrapper, '25')
    await wrapper.get('[data-testid="param-value"]').trigger('focusout')
    await wrapper.get('[data-testid="param-value"]').trigger('blur')
    await flushPromises()
    await wrapper.setProps({ armed: false })
    expect(wrapper.emitted('write')).toBeUndefined()
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    expect(wrapper.emitted('write')).toEqual([[25, false]])
  })

  it('opens the list on a click in the field, and typing still filters it', async () => {
    const wrapper = mountRow({ param: trainer, meta: trainerMeta })
    const field = wrapper.get('[data-testid="param-value"]')
    await field.trigger('click')
    await flushPromises()
    expect(document.querySelectorAll('[data-testid="param-option"]')).toHaveLength(3)
    await type(wrapper, 'lev')
    expect(document.querySelectorAll('[data-testid="param-option"]')).toHaveLength(2)

    const plain = mountRow()
    await plain.get('[data-testid="param-value"]').trigger('click')
    await flushPromises()
    expect(document.querySelectorAll('[data-testid="param-option"]')).toHaveLength(2)
  })

  it('leaves room for the longest number in the list, also while it is filtered', async () => {
    const wrapper = mountRow({
      param: { name: 'SERIAL1_BAUD', value: 57, param_type: 'int32', index: 5, default_value: 57 },
      meta: meta({
        name: 'SERIAL1_BAUD',
        options: [
          { value: 57, label: '57600' },
          { value: 12500000, label: '12.5MBaud' },
        ],
      }),
    })
    const widths = () =>
      [...document.querySelectorAll<HTMLElement>('[data-testid="param-option-value"]')].map(
        (e) => e.style.width,
      )
    await wrapper.get('[data-testid="param-value"]').trigger('click')
    await flushPromises()
    expect(widths()).toEqual(['max(2.5rem, 9ch)', 'max(2.5rem, 9ch)'])
    await type(wrapper, '12.5M')
    await type(wrapper, '12.5MB')
    expect(widths()).toEqual(['max(2.5rem, 9ch)'])
  })

  it('keeps a draft whose write failed for Write instead of retrying on every blur', async () => {
    const wrapper = mountRow()
    await type(wrapper, '25')
    await wrapper.setProps({ failed: true })
    await wrapper.get('[data-testid="param-value"]').trigger('blur')
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('write')).toBeUndefined()
    await wrapper.get('[data-testid="param-write"]').trigger('click')
    expect(wrapper.emitted('write')).toEqual([[25, false]])
  })

  it('moves through bits with the arrows and ticks one with Space', async () => {
    const options: Param = { name: 'ACRO_OPTIONS', value: 0, param_type: 'int8', index: 5, default_value: 0 }
    const optionsMeta = meta({
      name: 'ACRO_OPTIONS',
      units: null,
      min: null,
      max: null,
      bits: [
        { bit: 0, label: 'Air-mode' },
        { bit: 2, label: 'Rate Loop Only' },
      ],
    })
    const wrapper = mountRow({ param: options, meta: optionsMeta })
    const field = wrapper.get<HTMLInputElement>('[data-testid="param-value"]')
    field.element.focus()
    await field.trigger('keydown', { key: 'ArrowDown' })
    await field.trigger('keydown', { key: 'ArrowDown' })
    await flushPromises()
    const bits = document.querySelectorAll<HTMLElement>('[data-testid="param-bit"]')
    expect(field.attributes('aria-activedescendant')).toBe(bits[1]?.id)
    expect(field.attributes('aria-controls')).toBe(bits[1]?.parentElement?.id)
    await field.trigger('keydown', { key: ' ' })
    await flushPromises()
    expect(field.element.value).toBe('4')
    expect(bits[1]?.getAttribute('aria-selected')).toBe('true')
    await field.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('write')).toEqual([[4, false]])
  })

  it('shows Write after a failed write even if the disabled field never reported blur', async () => {
    const wrapper = mountRow()
    await type(wrapper, '25')
    await wrapper.get('[data-testid="param-value"]').trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(wrapper.emitted('write')).toEqual([[25, false]])
    // The write runs (field disabled), then fails: the draft stays.
    await wrapper.setProps({ writing: true })
    await wrapper.setProps({ writing: false, failed: true })
    await flushPromises()
    expect(wrapper.find('[data-testid="param-write"]').exists()).toBe(true)
    expect(document.activeElement).toBe(wrapper.get('[data-testid="param-value"]').element)
  })

  it('keeps unreadable text when a bit is clicked, instead of replacing it', async () => {
    const options: Param = { name: 'ACRO_OPTIONS', value: 0, param_type: 'int8', index: 5, default_value: 0 }
    const optionsMeta = meta({
      name: 'ACRO_OPTIONS',
      units: null,
      min: null,
      max: null,
      bits: [
        { bit: 0, label: 'Air-mode' },
        { bit: 2, label: 'Rate Loop Only' },
      ],
    })
    const wrapper = mountRow({ param: options, meta: optionsMeta })
    await type(wrapper, '5a')
    const field = wrapper.get<HTMLInputElement>('[data-testid="param-value"]')
    await field.trigger('keydown', { key: 'ArrowDown' })
    await flushPromises()
    const bit = document.querySelector<HTMLElement>('[data-testid="param-bit"]')!
    expect(bit.getAttribute('aria-disabled')).toBe('true')
    bit.click()
    await flushPromises()
    expect(field.element.value).toBe('5a')

    // An empty field starts from no bits.
    await type(wrapper, '')
    document.querySelector<HTMLElement>('[data-testid="param-bit"]')!.click()
    await flushPromises()
    expect(field.element.value).toBe('1')
  })

  it('opens the whole option list from the keyboard after typing filtered it', async () => {
    const wrapper = mountRow({ param: trainer, meta: trainerMeta })
    await type(wrapper, 'limit')
    const field = wrapper.get<HTMLInputElement>('[data-testid="param-value"]')
    expect(document.querySelectorAll('[data-testid="param-option"]')).toHaveLength(1)
    await field.trigger('keydown', { key: 'Escape' })
    await field.trigger('keydown', { key: 'ArrowDown' })
    await flushPromises()
    expect(document.querySelectorAll('[data-testid="param-option"]')).toHaveLength(3)
  })
})
