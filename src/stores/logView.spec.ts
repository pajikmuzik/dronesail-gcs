import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { logSummary } from '@/test/logFixtures'
import type { LogOpened, LogSummary, SavedLog } from '@/services/logsApi'

const api = vi.hoisted(() => ({
  logOpenSaved: vi.fn(),
  logOpenFile: vi.fn(),
  logClose: vi.fn(async () => undefined),
  logExport: vi.fn(),
}))
vi.mock('@/services/logsApi', () => api)

const { useLogViewStore, MAX_FIELDS } = await import('./logView')
const { useToastStore } = await import('@/ui/toasts')

const FILE = { file_name: 'flight.bin' } as SavedLog

async function opened(overrides: Partial<LogSummary> = {}) {
  const view = useLogViewStore()
  api.logOpenSaved.mockResolvedValue({
    outcome: 'opened',
    log_id: 7,
    summary: logSummary(overrides),
  } satisfies LogOpened)
  expect(await view.openSaved(FILE, 'vehicle')).toBe(true)
  return view
}

describe('logView store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.clearAllMocks()
  })

  it('plots attitude and altitude first, one plot per unit', async () => {
    const view = await opened()
    expect(view.plots.map((p) => [p.unit, p.fields.map((f) => f.key)])).toEqual([
      ['deg', ['ATT.Roll', 'ATT.Pitch']],
      ['m', ['POS.RelHomeAlt']],
    ])
    expect(view.view).toEqual({ start_s: 0, end_s: 100 })
  })

  it('keeps the colour of a field and gives a freed one to the next', async () => {
    const view = await opened()
    view.toggle({ message: 'ATT', field: 'Roll' })
    view.toggle({ message: 'ATT', field: 'Yaw' })
    expect(view.plotted.map((f) => [f.key, f.slot])).toEqual([
      ['ATT.Pitch', 1],
      ['POS.RelHomeAlt', 0],
      ['ATT.Yaw', 0],
    ])
  })

  it('stops at six fields and ignores fields the log does not have', async () => {
    const view = await opened()
    view.toggle({ message: 'NONE', field: 'X' })
    expect(view.plotted).toHaveLength(3)
    for (const field of ['DesRoll', 'DesPitch', 'DesYaw', 'Yaw']) view.toggle({ message: 'ATT', field })
    expect(view.plotted).toHaveLength(MAX_FIELDS)
    expect(view.full).toBe(true)
    expect(view.isPlotted({ message: 'ATT', field: 'Yaw' })).toBe(false)
  })

  it('remembers what was plotted for the next log', async () => {
    const view = await opened()
    view.clearFields()
    view.toggle({ message: 'VIBE', field: 'Clip' })
    view.close()
    expect(api.logClose).toHaveBeenCalledOnce()
    await opened()
    expect(view.plotted.map((f) => f.key)).toEqual(['VIBE.Clip'])
  })

  it('zooms within the log, around the replay time when it is in view', async () => {
    const view = await opened()
    view.seek(20)
    view.zoom(0.5)
    expect(view.view).toEqual({ start_s: 10, end_s: 60 })
    expect(view.zoomed).toBe(true)
    view.show(-20, 30)
    expect(view.view).toEqual({ start_s: 0, end_s: 50 })
    view.show(50, 50)
    expect(view.view.end_s - view.view.start_s).toBeCloseTo(0.1)
    view.showAll()
    expect(view.zoomed).toBe(false)
  })

  it('takes the view along with the replay and stops at the end', async () => {
    const view = await opened()
    view.show(0, 20)
    view.seek(50)
    expect(view.view).toEqual({ start_s: 40, end_s: 60 })
    view.nextSpeed()
    view.togglePlay()
    view.advance(6)
    // Off the right edge: the next page.
    expect(view.time).toBe(62)
    expect(view.view).toEqual({ start_s: 62, end_s: 82 })
    view.advance(60)
    expect([view.time, view.playing]).toEqual([100, false])
    view.togglePlay()
    expect([view.time, view.playing]).toEqual([0, true])
  })

  it('knows the mode and whether it was armed', async () => {
    const view = await opened()
    expect([view.mode?.name, view.armed]).toEqual(['GUIDED', false])
    view.seek(40)
    expect([view.mode?.name, view.armed]).toEqual(['RTL', true])
    await opened({ armed: null, modes: [] })
    expect([view.mode, view.armed]).toEqual([null, null])
  })

  it('says why a file could not be opened, and nothing when cancelled', async () => {
    const view = useLogViewStore()
    api.logOpenFile.mockResolvedValue({ outcome: 'cancelled' })
    expect(await view.openFile()).toBe(false)
    expect(useToastStore().items).toHaveLength(0)
    api.logOpenSaved.mockRejectedValue('disk')
    expect(await view.openSaved(FILE, 'vehicle')).toBe(false)
    expect(useToastStore().items).toHaveLength(1)
    expect([view.log, view.opening]).toEqual([null, false])
  })

  it('exports the visible part under the name of the log', async () => {
    const view = await opened()
    view.show(10, 20)
    api.logExport.mockResolvedValue({ outcome: 'saved', file_name: 'a.csv', rows: 5 })
    expect(await view.exportCsv({ kind: 'message', message: 'GPS[0]' }, true)).toBe(true)
    expect(api.logExport).toHaveBeenCalledWith(
      expect.objectContaining({
        log_id: 7,
        window: { start_s: 10, end_s: 20 },
        file_stem: 'flight-GPS_0_',
      }),
    )
  })
})
