import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import type { FileDownloadResult, FileListResult, VehicleFile } from '@/services/filesApi'
import type { VehicleInfo } from '@/services/gcsApi'
import { mountWithApp } from '@/test/utils'
import { vehicle, showFirstActive } from '@/test/gcsFixtures'

const api = vi.hoisted(() => ({
  vehicleFiles: vi.fn(),
  vehicleFilesSearch: vi.fn(),
  vehicleFilesChange: vi.fn(),
  vehicleFilesCancel: vi.fn(),
  localFolderPick: vi.fn(),
  localFolderMake: vi.fn(),
  localFilesPick: vi.fn(),
  vehicleFileDownload: vi.fn(),
  vehicleFileUpload: vi.fn(),
}))
vi.mock('@/services/filesApi', () => api)

const { useGcsStore } = await import('@/stores/gcs')
const { useFilesStore } = await import('@/stores/files')
const { useParamsStore } = await import('@/stores/params')
const { useFlightStore } = await import('@/stores/flight')
const { useToastStore } = await import('@/ui/toasts')
const { default: FilesPage } = await import('./FilesPage.vue')

const dir = (path: string): VehicleFile => ({
  name: path.split('/').at(-1)!,
  path,
  is_dir: true,
  size_bytes: null,
  modified_utc_s: null,
})
const file = (path: string, size_bytes: number | null = 1000): VehicleFile => ({
  ...dir(path),
  is_dir: false,
  size_bytes,
})

const CARD: Record<string, VehicleFile[]> = {
  '/': [file('/b.txt'), file('/a10.txt'), file('/a9.txt'), dir('/@SYS'), dir('/APM')],
  '/APM': [dir('/APM/LOGS'), dir('/APM/scripts'), file('/APM/x.parm')],
  '/APM/LOGS': [file('/APM/LOGS/1.BIN'), file('/APM/LOGS/2.BIN', 3000)],
  '/APM/scripts': [dir('/APM/scripts/modules'), file('/APM/scripts/hello.lua')],
  '@SYS': [file('@SYS/threads.txt', null)],
}
const done = (files: VehicleFile[]): FileListResult => ({ outcome: 'done', files })
const failed = (kind: 'timed_out' | 'not_found' | 'armed' | 'cancelled') => ({
  outcome: 'failed' as const,
  error: { kind },
  done: 0,
})

function setVehicle(patch: Partial<VehicleInfo> = {}) {
  const gcs = useGcsStore()
  gcs.snapshot = { ...gcs.snapshot, vehicles: [vehicle({ system_id: 1, ...patch })] }
}

/** The first one is active. */
function setVehicles(ids: number[]) {
  showFirstActive(ids.map((system_id) => vehicle({ system_id })))
}

async function mountPage(patch: Partial<VehicleInfo> = {}) {
  const wrapper = mountWithApp(FilesPage)
  setVehicle(patch)
  await flushPromises()
  const get = (id: string) => wrapper.get(`[data-testid="${id}"]`)
  const has = (id: string) => wrapper.find(`[data-testid="${id}"]`).exists()
  const click = async (id: string) => {
    await get(id).trigger('click')
    await flushPromises()
  }
  const tick = (name: string) => get(`file-${name}`).get('input').setValue(true)
  const disabled = (id: string) => get(id).attributes('disabled') !== undefined
  const names = () => wrapper.findAll('tbody tr').map((r) => r.attributes('data-testid')!.slice(5))
  return { wrapper, get, has, click, tick, disabled, names }
}
/** Dialogs are drawn at the end of the page. */
const dialogButton = (text: string) =>
  [
    ...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button, [role="alertdialog"] button'),
  ].find((b) => b.textContent?.trim() === text)!
async function answer(text: string) {
  dialogButton(text).click()
  await flushPromises()
}
async function typeName(name: string) {
  const input = document.querySelector<HTMLInputElement>('[data-testid="file-name-form"] input')!
  input.value = name
  input.dispatchEvent(new Event('input'))
  await flushPromises()
}
const titles = () => useToastStore().items.map((i) => i.title)

enableAutoUnmount(afterEach)
beforeEach(() => {
  vi.resetAllMocks()
  api.vehicleFiles.mockImplementation(async (_: number, path: string) =>
    CARD[path] ? done(CARD[path]) : failed('not_found'),
  )
  api.vehicleFilesCancel.mockResolvedValue(undefined)
  api.vehicleFilesChange.mockResolvedValue({ outcome: 'done' })
  api.vehicleFileUpload.mockResolvedValue({ outcome: 'done' })
  api.localFolderPick.mockResolvedValue({ id: 7, name: 'Downloads' })
  api.localFolderMake.mockImplementation(async (_: number, name: string) => ({ outcome: 'made', name }))
  api.vehicleFileDownload.mockImplementation(
    async (_: number, _path: string, _folder: number, names: string[]): Promise<FileDownloadResult> => ({
      outcome: 'done',
      file_name: names.at(-1)!,
      bytes: 1,
    }),
  )
})

describe('looking around', () => {
  it('shows folders first, numbers in order, and leaves out the places', async () => {
    const { names } = await mountPage()
    expect(names()).toEqual(['APM', 'a9.txt', 'a10.txt', 'b.txt'])
  })

  it('reads a folder once and keeps the ticks while telemetry comes in', async () => {
    const { tick, get } = await mountPage()
    await tick('b.txt')
    for (let i = 0; i < 3; i++) {
      setVehicle({ heartbeat_age_ms: i })
      await flushPromises()
    }
    expect(api.vehicleFiles).toHaveBeenCalledTimes(1)
    expect(get('files-summary').text()).toContain('1 selected')
  })

  it('opens a place and goes back up', async () => {
    const { click, names, get } = await mountPage()
    await click('files-place-scripts')
    expect(names()).toEqual(['modules', 'hello.lua'])
    await click('files-crumb-1')
    expect(get('files-here').text()).toBe('APM')
  })

  it('gives up the folder being read when another is opened', async () => {
    const { click, names } = await mountPage()
    let answerSlow!: (result: FileListResult) => void
    api.vehicleFiles.mockImplementationOnce(() => new Promise((resolve) => (answerSlow = resolve)))
    await click('files-place-logs')
    api.vehicleFilesCancel.mockImplementation(async () => answerSlow(failed('cancelled')))
    await click('files-place-scripts')
    expect(names()).toEqual(['modules', 'hello.lua'])
  })

  it('says why a folder could not be read, without the old count', async () => {
    const { click, get } = await mountPage()
    api.vehicleFiles.mockResolvedValue(failed('timed_out'))
    await click('files-refresh')
    expect(get('files-error').text()).toContain('answer the file request')
    expect(get('files-summary').text()).toBe('')
  })

  it('shows a size that is not known as a dash and changes nothing in status files', async () => {
    const { click, get, has, tick, disabled } = await mountPage()
    await click('files-place-status')
    expect(get('file-threads.txt').findAll('td')[1]!.text()).toBe('—')
    await tick('threads.txt')
    expect(has('files-upload')).toBe(false)
    expect(disabled('files-download')).toBe(false)
    expect(disabled('files-delete')).toBe(true)
  })

  it('offers to make a missing scripts folder', async () => {
    api.vehicleFiles.mockImplementation(async (_: number, path: string) =>
      path === '/' ? done([dir('/APM')]) : failed('not_found'),
    )
    const { click } = await mountPage()
    await click('files-place-scripts')
    await click('files-make-scripts')
    expect(api.vehicleFilesChange).toHaveBeenCalledWith(1, { kind: 'create_folder', path: '/APM/scripts' })
  })
})

it('only looks while armed', async () => {
  const { tick, disabled, has, click, names } = await mountPage({ armed: true })
  await tick('b.txt')
  expect(has('files-armed')).toBe(true)
  for (const id of ['files-download', 'files-rename', 'files-delete', 'files-upload', 'files-new-folder']) {
    expect(disabled(id), id).toBe(true)
  }
  await click('files-place-logs')
  expect(names()).toEqual(['1.BIN', '2.BIN'])
})

describe('downloads', () => {
  it('takes several files and whole folders into the picked folder', async () => {
    api.vehicleFilesSearch.mockResolvedValue(
      done([dir('/APM/scripts/modules'), file('/APM/scripts/hello.lua'), file('/APM/scripts/modules/m.lua')]),
    )
    api.localFolderMake.mockResolvedValue({ outcome: 'made', name: 'scripts (1)' })
    const { click, tick } = await mountPage()
    await click('files-place-card')
    await useFilesStore().open('/APM')
    await flushPromises()
    await tick('scripts')
    await tick('x.parm')
    await click('files-download')
    expect(api.localFolderMake).toHaveBeenCalledWith(7, 'scripts', [['modules']])
    expect(api.vehicleFileDownload.mock.calls).toEqual([
      [1, '/APM/scripts/hello.lua', 7, ['scripts (1)', 'hello.lua']],
      [1, '/APM/scripts/modules/m.lua', 7, ['scripts (1)', 'modules', 'm.lua']],
      [1, '/APM/x.parm', 7, ['x.parm']],
    ])
    expect(titles()).toEqual(['3 files downloaded'])
  })

  it('does nothing when no folder is picked', async () => {
    api.localFolderPick.mockResolvedValue(null)
    const { click, tick } = await mountPage()
    await tick('b.txt')
    await click('files-download')
    expect(api.vehicleFileDownload).not.toHaveBeenCalled()
    expect(titles()).toEqual([])
  })

  it('goes on after a file that is gone, and stops when the vehicle arms', async () => {
    api.vehicleFileDownload.mockResolvedValueOnce(failed('not_found')).mockResolvedValueOnce(failed('armed'))
    const { click, get } = await mountPage()
    await get('files-tick-all').setValue(false)
    await get('files-tick-all').setValue(true)
    await get('file-APM').get('input').setValue(false)
    await click('files-download')
    expect(api.vehicleFileDownload).toHaveBeenCalledTimes(2)
    expect(titles()).toEqual(['0 of 3 files downloaded'])
    expect(useToastStore().items[0]!.description).toContain('armed')
  })

  it('shows progress over all files and can be stopped', async () => {
    let finish!: (result: FileDownloadResult) => void
    api.vehicleFileDownload.mockImplementation(() => new Promise((resolve) => (finish = resolve)))
    api.vehicleFilesCancel.mockImplementation(async () => finish(failed('cancelled')))
    const { click, get, has } = await mountPage()
    await click('files-place-logs')
    await get('files-tick-all').setValue(true)
    await click('files-download')
    finish({ outcome: 'done', file_name: '1.BIN', bytes: 1000 })
    await flushPromises()
    setVehicle({
      file_transfer: { task: 'download', path: '/APM/LOGS/2.BIN', done: 1000, total: 3000, bytes_per_s: 500 },
    })
    await flushPromises()
    expect(get('files-job').text()).toContain('2 of 2')
    expect(get('files-job').get('[role="progressbar"]').attributes('aria-valuenow')).toBe('50')
    await click('files-stop')
    expect(has('files-job')).toBe(false)
    expect(api.vehicleFileDownload).toHaveBeenCalledTimes(2)
  })
})

describe('uploads', () => {
  it('asks before it replaces, and replaces only what it named', async () => {
    api.localFilesPick.mockResolvedValue([
      { id: 1, name: 'HELLO.lua' },
      { id: 2, name: 'new.lua' },
    ])
    const { click } = await mountPage()
    await click('files-place-scripts')
    await click('files-upload')
    expect(api.vehicleFileUpload).not.toHaveBeenCalled()
    expect(document.querySelector('[data-testid="files-replace-list"]')!.textContent).toContain('hello.lua')
    await answer('Replace')
    expect(api.vehicleFileUpload.mock.calls).toEqual([
      [1, 1, '/APM/scripts/HELLO.lua', true],
      [1, 2, '/APM/scripts/new.lua', false],
    ])
    expect(titles()).toContain('2 files uploaded')
  })

  it('names a part file left by an upload that broke off', async () => {
    api.vehicleFiles.mockResolvedValue(done([file('/a.lua.part')]))
    api.localFilesPick.mockResolvedValue([{ id: 1, name: 'a.lua' }])
    const { click } = await mountPage()
    await click('files-upload')
    expect(document.querySelector('[data-testid="files-replace-list"]')!.textContent).toBe('a.lua.part')
    await answer('Replace')
    expect(api.vehicleFileUpload).toHaveBeenCalledWith(1, 1, '/a.lua', true)
  })

  it('does not put a file where a folder is', async () => {
    api.localFilesPick.mockResolvedValue([{ id: 1, name: 'modules' }])
    const { click } = await mountPage()
    await click('files-place-scripts')
    await click('files-upload')
    expect(api.vehicleFileUpload).not.toHaveBeenCalled()
    expect(titles()).toEqual(["modules wasn't uploaded"])
  })
})

describe('changes', () => {
  it('names what is deleted, with everything inside', async () => {
    const inside = [file('/APM/LOGS/1.BIN'), file('/APM/LOGS/2.BIN')]
    api.vehicleFilesSearch.mockResolvedValue(done(inside))
    const { click, tick } = await mountPage()
    await useFilesStore().open('/APM')
    await flushPromises()
    await tick('LOGS')
    await click('files-delete')
    expect(api.vehicleFilesChange).not.toHaveBeenCalled()
    expect(document.querySelector('[role="alertdialog"], [role="dialog"]')!.textContent).toContain(
      'Delete 1 folder, 2 files?',
    )
    expect(document.querySelector('[data-testid="files-delete-list"]')!.textContent).toContain(
      'LOGS, with 2 files',
    )
    await answer('Delete')
    expect(api.vehicleFilesChange).toHaveBeenCalledWith(1, {
      kind: 'remove',
      items: [
        { path: '/APM/LOGS', is_dir: true },
        { path: '/APM/LOGS/1.BIN', is_dir: false },
        { path: '/APM/LOGS/2.BIN', is_dir: false },
      ],
    })
  })

  it('says how far a delete got', async () => {
    api.vehicleFilesChange.mockResolvedValue({ ...failed('timed_out'), done: 1 })
    const { click, tick } = await mountPage()
    await tick('b.txt')
    await tick('a9.txt')
    await click('files-delete')
    await answer('Delete')
    expect(titles()).toEqual(['1 of 2 deleted'])
  })

  it('keeps the rename dialog open with the reason when it fails', async () => {
    const { click, tick } = await mountPage()
    await tick('b.txt')
    await click('files-rename')
    const type = async (name: string) => {
      await typeName(name)
      await answer('Rename')
    }
    await type('A9.TXT')
    expect(api.vehicleFilesChange).not.toHaveBeenCalled()
    api.vehicleFilesChange.mockResolvedValueOnce(failed('timed_out'))
    await type('c.txt')
    expect(api.vehicleFilesChange).toHaveBeenCalledWith(1, { kind: 'rename', from: '/b.txt', to: '/c.txt' })
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain('answer the file request')
    await type('c.txt')
    expect(document.querySelector('[data-testid="file-name-form"]')).toBeNull()
  })
})

describe('changed scripts', () => {
  function setScripting(value: number) {
    const params = useParamsStore()
    const param = { name: 'SCR_ENABLE', value, param_type: 'int8', index: 0, default_value: 0 }
    params.list = { system_id: 1, params: [param] } as unknown as typeof params.list
  }

  async function uploadScript(patch: Partial<VehicleInfo> = {}) {
    api.localFilesPick.mockResolvedValue([{ id: 2, name: 'new.lua' }])
    const page = await mountPage(patch)
    const load = vi.spyOn(useParamsStore(), 'ensureLoaded').mockImplementation(() => undefined)
    // Not read yet: the button waits for the answer.
    await page.click('files-place-scripts')
    await page.click('files-upload')
    return { ...page, load }
  }

  it('offers a restart, and is content once the vehicle took it', async () => {
    const { click, has, load, disabled } = await uploadScript()
    const run = vi.spyOn(useFlightStore(), 'run').mockResolvedValue(true)
    expect(load).toHaveBeenCalled()
    expect(disabled('scripts-restart')).toBe(true)
    setScripting(1)
    await flushPromises()
    await click('scripts-restart')
    expect(run).toHaveBeenCalledWith(1, { kind: 'restart_scripts' }, expect.any(String))
    expect(has('scripts-note')).toBe(false)
  })

  it('says when scripting is off, also after switching between vehicles', async () => {
    const { get, has, load } = await uploadScript()
    setScripting(0)
    await flushPromises()
    expect(get('scripts-note').text()).toContain('SCR_ENABLE is 0')
    expect(has('scripts-restart')).toBe(false)
    // The other vehicle's scripts were not changed, and its parameters are its own.
    setVehicles([2, 1])
    await flushPromises()
    expect(has('scripts-note')).toBe(false)
    expect(load).toHaveBeenCalledTimes(1)
  })

  it('looks scripting up once a vehicle that just booted has started', async () => {
    const { has, load } = await uploadScript({ starting: true })
    expect(has('scripts-note')).toBe(true)
    load.mockClear()
    setVehicle({ starting: false })
    await flushPromises()
    expect(load).toHaveBeenCalled()
  })

  it('asks for a restart after a folder of modules was renamed', async () => {
    const { click, tick, has } = await mountPage()
    vi.spyOn(useParamsStore(), 'ensureLoaded').mockImplementation(() => undefined)
    await click('files-place-scripts')
    await tick('modules')
    await click('files-rename')
    await typeName('mods')
    await answer('Rename')
    expect(has('scripts-note')).toBe(true)
  })

  it('offers no restart while armed, and needs none after a reboot', async () => {
    const { disabled, has } = await uploadScript()
    setVehicle({ armed: true })
    await flushPromises()
    expect(disabled('scripts-restart')).toBe(true)
    setVehicle({ reboots: 1 })
    await flushPromises()
    expect(has('scripts-note')).toBe(false)
  })

  it('says nothing about a file elsewhere', async () => {
    api.localFilesPick.mockResolvedValue([{ id: 2, name: 'new.lua' }])
    const { click, has } = await mountPage()
    await click('files-upload')
    expect(api.vehicleFileUpload).toHaveBeenCalled()
    expect(has('scripts-note')).toBe(false)
  })
})

describe('several vehicles', () => {
  it('uploads nothing when another vehicle is shown since the files were picked', async () => {
    let pick!: (files: { id: number; name: string }[]) => void
    api.localFilesPick.mockImplementation(() => new Promise((resolve) => (pick = resolve)))
    const { click, names } = await mountPage()
    await click('files-upload')
    setVehicles([2, 1])
    await flushPromises()
    expect(names(), 'its folder is read meanwhile').toContain('APM')
    pick([{ id: 1, name: 'new.txt' }])
    await flushPromises()
    expect(api.vehicleFileUpload).not.toHaveBeenCalled()
    expect(titles()).toEqual(['Nothing was uploaded'])
  })

  it('closes a question about the other vehicle', async () => {
    const { click, tick } = await mountPage()
    await tick('b.txt')
    await click('files-delete')
    expect(dialogButton('Delete')).toBeDefined()
    setVehicles([2, 1])
    await flushPromises()
    expect(dialogButton('Delete')).toBeUndefined()
    expect(api.vehicleFilesChange).not.toHaveBeenCalled()
  })

  it('goes on with a download from the first one while the second is looked at', async () => {
    let finish!: (result: FileDownloadResult) => void
    api.vehicleFileDownload.mockImplementation(() => new Promise((resolve) => (finish = resolve)))
    const { click, tick, get, names, disabled } = await mountPage()
    await tick('b.txt')
    await tick('a9.txt')
    await click('files-download')
    setVehicles([2, 1])
    await flushPromises()
    await click('files-place-logs')
    expect(names()).toEqual(['1.BIN', '2.BIN'])
    expect(get('files-job').text()).toContain('Vehicle 1')
    expect(disabled('files-upload')).toBe(true)
    finish({ outcome: 'done', file_name: 'a9.txt', bytes: 1 })
    await flushPromises()
    expect(api.vehicleFileDownload.mock.calls.map((c) => c[0])).toEqual([1, 1])
  })
})

it('does not tick a new file that has the name of a deleted one', async () => {
  const { click, tick, get } = await mountPage()
  await tick('b.txt')
  api.vehicleFiles.mockResolvedValueOnce(done([file('/a9.txt')]))
  await click('files-refresh')
  await click('files-refresh')
  expect(get('files-summary').text()).not.toContain('selected')
})
