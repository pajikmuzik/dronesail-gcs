import { afterEach, describe, expect, it } from 'vitest'
import { defineComponent } from 'vue'
import { flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import { useUnits } from '@/composables/useUnits'
import { familyOf, knownIds } from './liveLayout'
import { buildTiles, DEFAULT_TILES, TILE_IDS } from './tileCatalog'
import { actionsForFamily, DEFAULT_ACTIONS } from './actionCatalog'
import LayoutEditor from './LayoutEditor.vue'

describe('live layout', () => {
  it('groups vehicle classes into families', () => {
    expect(familyOf('boat')).toBe('rover')
    expect(familyOf('quad_plane')).toBe('quad_plane')
    expect(familyOf(undefined)).toBe('copter')
  })

  it('keeps only known ids, once each, in order', () => {
    expect(knownIds(['gps', 'nope', 'altitude', 'gps'], TILE_IDS)).toEqual(['gps', 'altitude'])
  })

  it('has only real tiles and actions in the defaults', () => {
    for (const [family, ids] of Object.entries(DEFAULT_TILES)) {
      expect(knownIds(ids, TILE_IDS), family).toEqual([...ids])
    }
    for (const [family, ids] of Object.entries(DEFAULT_ACTIONS)) {
      const known = new Set(actionsForFamily(family as keyof typeof DEFAULT_ACTIONS).map((a) => a.id))
      expect(knownIds(ids, known), family).toEqual([...ids])
    }
  })

  it('shows "—" for every tile without telemetry, never 0', () => {
    let units!: ReturnType<typeof useUnits>
    mountWithApp(
      defineComponent({
        setup: () => {
          units = useUnits()
          return () => null
        },
      }),
    )
    const tiles = buildTiles([...TILE_IDS], { tm: null, t: (key) => key, units, lowBandwidth: false })
    expect(tiles).toHaveLength(TILE_IDS.size)
    expect(tiles.every((tile) => tile.value === null && tile.ageMs === null && tile.sub === '')).toBe(true)
  })
})

describe('LayoutEditor', () => {
  afterEach(() => {
    document.body.innerHTML = ''
  })

  it('adds, moves and removes items, and saves only on Save', async () => {
    const wrapper = mountWithApp(LayoutEditor, {
      attachTo: document.body,
      props: {
        open: true,
        title: 'Tiles',
        description: 'Pick',
        items: [
          { id: 'a', label: 'Alpha' },
          { id: 'b', label: 'Bravo' },
          { id: 'c', label: 'Charlie' },
        ],
        selected: ['a', 'b'],
        defaults: ['a'],
      },
    })
    await flushPromises()
    const click = async (selector: string) => {
      ;(document.querySelector(selector) as HTMLElement).click()
      await flushPromises()
    }
    await click('[data-available="c"]')
    await click('[data-shown="c"] button[aria-label="Move Charlie up"]')
    await click('[data-shown="a"] button[aria-label="Remove Alpha"]')
    expect(wrapper.emitted('save')).toBeUndefined()
    await click('[data-testid="layout-save"]')
    expect(wrapper.emitted('save')).toEqual([[['c', 'b']]])
    wrapper.unmount()
  })
})
