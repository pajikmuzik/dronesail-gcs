import { describe, expect, it } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import SegmentedControl from './SegmentedControl.vue'
import { mountWithApp } from '@/test/utils'

const options = [
  { value: 'plan', label: 'Plan' },
  { value: 'live', label: 'Live' },
] as const

function harness(initial: 'plan' | 'live') {
  const value = ref<'plan' | 'live'>(initial)
  const Host = defineComponent(
    () => () =>
      h(SegmentedControl, {
        options,
        label: 'View',
        modelValue: value.value,
        'onUpdate:modelValue': (v: string) => (value.value = v as 'plan' | 'live'),
      }),
  )
  return { value, wrapper: mountWithApp(Host) }
}

describe('SegmentedControl', () => {
  it('selects the clicked option', async () => {
    const { value, wrapper } = harness('live')
    await wrapper.findAll('button')[0]!.trigger('click')
    expect(value.value).toBe('plan')
  })

  it('keeps the selection when the active option is clicked again', async () => {
    const { value, wrapper } = harness('live')
    await wrapper.findAll('button')[1]!.trigger('click')
    expect(value.value).toBe('live')
  })

  it('marks the active option as pressed for assistive technology', () => {
    const { wrapper } = harness('plan')
    const [plan, live] = wrapper.findAll('button')
    expect(plan!.attributes('data-state')).toBe('on')
    expect(live!.attributes('data-state')).toBe('off')
  })
})
