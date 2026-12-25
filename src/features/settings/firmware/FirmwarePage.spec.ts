import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises } from '@vue/test-utils'
import type { FirmwareBoard, FirmwareFile, FirmwareRelease, FlashStatus } from '@/services/firmwareApi'
import type { SerialPortInfo, VehicleInfo } from '@/services/gcsApi'
import { link, vehicle } from '@/test/gcsFixtures'
import { mountWithApp } from '@/test/utils'

const api = vi.hoisted(() => ({
  firmwareList: vi.fn(),
  firmwareListUpdate: vi.fn(),
  firmwareReleases: vi.fn(),
  firmwareDownload: vi.fn(),
  firmwarePick: vi.fn(),
  firmwareFlash: vi.fn(),
  firmwareFlashCancel: vi.fn(),
  firmwareFlashDismiss: vi.fn(),
  subscribeFlash: vi.fn(),
}))
const ports = vi.hoisted(() => ({ listSerialPorts: vi.fn() }))
vi.mock('@/services/firmwareApi', () => api)
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  ...ports,
}))

const { useGcsStore } = await import('@/stores/gcs')
const { useFirmwareStore } = await import('@/stores/firmware')
const { useToastStore } = await import('@/ui/toasts')
const { default: FirmwarePage } = await import('./FirmwarePage.vue')

const BOARDS: FirmwareBoard[] = [
  ['CubeOrangePlus', 1063],
  ['MatekH743', 1013],
].map(([platform, board_id]) => ({
  platform: String(platform),
  board_id: Number(board_id),
  brand: null,
  manufacturer: null,
  usb_ids: [{ vid: 0x1209, pid: 0x5741 }],
  bootloader_names: [],
  vehicles: ['copter', 'plane'],
}))
const release = (patch: Partial<FirmwareRelease> = {}): FirmwareRelease => ({
  path: 'Copter/stable/CubeOrangePlus/arducopter.apj',
  platform: 'CubeOrangePlus',
  board_id: 1063,
  vehicle: 'copter',
  channel: 'stable',
  version: '4.7.3',
  git_sha: 'd9c5097c',
  image_bytes: 1_713_796,
  ...patch,
})
const RELEASES = [
  release({ path: 'Copter/beta/x.apj', channel: 'beta', version: '4.7.4-beta1' }),
  release(),
  release({ path: 'Plane/stable/x.apj', vehicle: 'plane', version: '4.6.0' }),
]
const file = (r: FirmwareRelease | null, id = 1, board_id = 1063): FirmwareFile => ({
  id,
  file_name: 'arducopter.apj',
  board_id,
  board_name: 'CubeOrangePlus',
  git_sha: 'd9c5097c',
  image_bytes: 1_713_796,
  ext_image_bytes: 0,
  release: r,
})
const BOARD_FOUND: Extract<FlashStatus, { state: 'done' }>['board'] = {
  port: 'usb1',
  board_id: 1063,
  board_rev: 0,
  bootloader_rev: 5,
  flash_bytes: 1_966_080,
  ext_flash_bytes: 0,
}
const usb = (name: string, patch: Partial<SerialPortInfo> = {}): SerialPortInfo => ({
  name,
  usb_vid: 0x1209,
  usb_pid: 0x5741,
  manufacturer: null,
  product: null,
  serial_number: null,
  hint: 'flight_controller',
  suggested_baud: null,
  ...patch,
})

function connect(patch: Partial<VehicleInfo> = {}, port = 'usb1') {
  const gcs = useGcsStore()
  gcs.snapshot = {
    ...gcs.snapshot,
    links: [link({ id: 1, config: { kind: 'serial', port, baud: 115200 } })],
    vehicles: [vehicle({ links: [1], board_id: 1063, ...patch })],
  }
}

enableAutoUnmount(afterEach)
let status: (s: FlashStatus) => void
beforeEach(() => {
  vi.resetAllMocks()
  document.body.innerHTML = ''
  ports.listSerialPorts.mockResolvedValue([usb('usb1'), usb('radio', { hint: 'telemetry_radio' })])
  api.firmwareList.mockResolvedValue({ outcome: 'done', list: { fetched_unix_s: 1e9, boards: BOARDS } })
  api.firmwareReleases.mockResolvedValue(RELEASES)
  api.firmwareDownload.mockImplementation((path: string) =>
    Promise.resolve({ outcome: 'ready', file: file(RELEASES.find((r) => r.path === path)!) }),
  )
  api.firmwareFlash.mockResolvedValue(null)
  api.subscribeFlash.mockImplementation((on: typeof status) => {
    status = on
    return Promise.resolve()
  })
})

async function mountPage(patch: Partial<VehicleInfo> | null = {}) {
  const wrapper = mountWithApp(FirmwarePage, { attachTo: document.body })
  if (patch) connect(patch)
  await flushPromises()
  return { wrapper, firmware: useFirmwareStore() }
}
type Page = Awaited<ReturnType<typeof mountPage>>['wrapper']
const press = async (page: Page, id: string) => {
  await page.get(`[data-testid="${id}"]`).trigger('click')
  await flushPromises()
}
const disabled = (page: Page, id: string) =>
  page.get(`[data-testid="${id}"]`).attributes('disabled') !== undefined
const inDialog = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`)
async function pressInDialog(id: string) {
  inDialog(id)!.click()
  await flushPromises()
}

describe('FirmwarePage', () => {
  it('goes online only when asked for the list', async () => {
    api.firmwareList.mockResolvedValue({ outcome: 'done', list: null })
    api.firmwareListUpdate.mockResolvedValue({
      outcome: 'failed',
      error: { kind: 'network', message: 'offline' },
    })
    const { wrapper } = await mountPage()
    expect(api.firmwareListUpdate).not.toHaveBeenCalled()
    await press(wrapper, 'firmware-get-list')
    expect(wrapper.text()).toContain('Couldn’t reach'.replace('’', "'"))
    expect(wrapper.text()).toContain('offline')
  })

  it('suggests the connected board, its vehicle type and the stable version', async () => {
    const { firmware, wrapper } = await mountPage({ class: 'plane', mav_type: 1 })
    expect(firmware.port).toBe('usb1')
    expect(firmware.board?.platform).toBe('CubeOrangePlus')
    expect(firmware.release?.version).toBe('4.6.0')
    expect(wrapper.find('[data-testid="firmware-port-radio"]').exists()).toBe(false)
    expect(disabled(wrapper, 'firmware-flash')).toBe(true)
    expect(disabled(wrapper, 'firmware-test')).toBe(true)
  })

  it('drops the file as soon as another version is chosen', async () => {
    const { firmware, wrapper } = await mountPage()
    await press(wrapper, 'firmware-download')
    expect(api.firmwareDownload).toHaveBeenCalledWith(RELEASES[1]!.path)
    expect(disabled(wrapper, 'firmware-flash')).toBe(false)
    firmware.pickedPath = RELEASES[0]!.path
    await flushPromises()
    expect(firmware.file).toBeNull()
    expect(disabled(wrapper, 'firmware-flash')).toBe(true)
  })

  it('keeps the file when the flash closes the link of the vehicle', async () => {
    const { firmware, wrapper } = await mountPage()
    await press(wrapper, 'firmware-download')
    useGcsStore().snapshot = { ...useGcsStore().snapshot, links: [], vehicles: [] }
    ports.listSerialPorts.mockResolvedValue([])
    await useGcsStore().refreshPorts()
    await flushPromises()
    expect(firmware.file?.id).toBe(1)
    expect(firmware.port).toBeNull()
  })

  it('never turns to another board when the chosen one is unplugged', async () => {
    const { firmware } = await mountPage(null)
    ports.listSerialPorts.mockResolvedValue([usb('usb1'), usb('usb2')])
    await useGcsStore().refreshPorts()
    expect(firmware.port).toBeNull()
    firmware.pickedPort = 'usb2'
    expect(firmware.port).toBe('usb2')
    ports.listSerialPorts.mockResolvedValue([usb('usb1')])
    await useGcsStore().refreshPorts()
    expect(firmware.port).toBeNull()
  })

  it.each([
    ['an armed vehicle', { armed: true }, 'armed'],
    ['firmware for another board', { board_id: 1013 }, 'never written'],
  ])('refuses %s', async (_, patch, text) => {
    const { firmware, wrapper } = await mountPage()
    await press(wrapper, 'firmware-download')
    connect(patch)
    await flushPromises()
    expect(wrapper.get('[data-testid="firmware-blocker"]').text()).toContain(text)
    expect(disabled(wrapper, 'firmware-flash')).toBe(true)
    expect(disabled(wrapper, 'firmware-test')).toBe(true)
    await firmware.flash(false)
    expect(api.firmwareFlash).not.toHaveBeenCalled()
  })

  it('flashes only after the tick and a hold of three seconds', async () => {
    const { wrapper } = await mountPage({ firmware_version: '4.6.2' })
    await press(wrapper, 'firmware-download')
    await press(wrapper, 'firmware-flash')
    expect(inDialog('flash-now')!.textContent).toContain('Copter 4.6.2')
    expect(inDialog('flash-new')!.textContent).toContain('Copter 4.7.3 (stable)')
    expect(inDialog('flash-type-change')).toBeNull()
    await pressInDialog('flash-next')

    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance'] })
    try {
      const hold = inDialog('flash-hold') as HTMLButtonElement
      expect(hold.disabled).toBe(true)
      await pressInDialog('flash-tick')
      expect(hold.disabled).toBe(false)
      hold.dispatchEvent(new PointerEvent('pointerdown', { cancelable: true }))
      vi.advanceTimersByTime(2500)
      hold.dispatchEvent(new PointerEvent('pointerup'))
      vi.advanceTimersByTime(2000)
      expect(api.firmwareFlash).not.toHaveBeenCalled()
      hold.dispatchEvent(new PointerEvent('pointerdown', { cancelable: true }))
      vi.advanceTimersByTime(3100)
    } finally {
      vi.useRealTimers()
    }
    await flushPromises()
    expect(api.firmwareFlash).toHaveBeenCalledExactlyOnceWith({ file_id: 1, port: 'usb1', dry_run: false })
    expect(inDialog('flash-hold')).toBeNull()
  })

  it('warns when the vehicle type changes', async () => {
    const { firmware, wrapper } = await mountPage()
    firmware.pickedVehicle = 'plane'
    await flushPromises()
    await press(wrapper, 'firmware-download')
    await press(wrapper, 'firmware-flash')
    expect(inDialog('flash-type-change')!.textContent).toContain('From Copter to Plane')
    expect(inDialog('flash-backup')).not.toBeNull()
  })

  it('closes the question when the vehicle arms or the board changes', async () => {
    const { wrapper } = await mountPage()
    await press(wrapper, 'firmware-download')
    await press(wrapper, 'firmware-flash')
    await pressInDialog('flash-next')
    connect({ armed: true })
    await flushPromises()
    expect(inDialog('flash-hold')).toBeNull()

    connect()
    await flushPromises()
    await press(wrapper, 'firmware-flash')
    // It starts from the first step again.
    expect(inDialog('flash-step-what')).not.toBeNull()
    useFirmwareStore().pickedPort = null
    await flushPromises()
    expect(inDialog('flash-step-what')).toBeNull()
  })

  it('asks to replug, stops while nothing is changed, and says what is left after a failure', async () => {
    const { wrapper } = await mountPage()
    await press(wrapper, 'firmware-download')
    const running = { state: 'running', dry_run: false, percent: null, board: null } as const
    status({ ...running, stage: 'waiting_for_board', replug: true, can_cancel: true })
    await flushPromises()
    expect(wrapper.find('[data-testid="flash-replug"]').exists()).toBe(true)
    await press(wrapper, 'flash-stop')
    expect(api.firmwareFlashCancel).toHaveBeenCalledOnce()

    status({ ...running, stage: 'writing', percent: 42, replug: false, can_cancel: false })
    await flushPromises()
    expect(wrapper.get('[role="progressbar"]').attributes('aria-valuenow')).toBe('42')
    expect(wrapper.find('[data-testid="flash-stop"]').exists()).toBe(false)
    expect(disabled(wrapper, 'firmware-download')).toBe(true)

    status({
      state: 'failed',
      dry_run: false,
      error: { kind: 'no_reply', stage: 'writing' },
      board: null,
      erased: true,
    })
    await flushPromises()
    const result = wrapper.get('[data-testid="flash-result"]').text()
    expect(result).toContain('no working firmware')
    expect(result).toContain('Writing the new firmware')
    expect(result).toContain('bootloader still works')
    await press(wrapper, 'flash-dismiss')
    expect(api.firmwareFlashDismiss).toHaveBeenCalledOnce()
    expect(useToastStore().items).toHaveLength(0)
  })

  it('tells how the flash ended when the page was left', async () => {
    const { wrapper } = await mountPage()
    status({
      state: 'running',
      dry_run: true,
      stage: 'identifying',
      percent: null,
      replug: false,
      board: null,
      can_cancel: true,
    })
    wrapper.unmount()
    const board = {
      port: 'usb1',
      board_id: 1063,
      board_rev: 0,
      bootloader_rev: 5,
      flash_bytes: 1,
      ext_flash_bytes: 0,
    }
    status({ state: 'done', dry_run: true, board, restarted: true })
    expect(useToastStore().items.map((x) => x.title)).toEqual(['Test run passed. Nothing was written.'])
  })

  it('names the exact build, not another one for the same board number', async () => {
    const bdshot = release({ path: 'Copter/stable/b.apj', platform: 'CubeOrangePlus-bdshot' })
    api.firmwareList.mockResolvedValue({
      outcome: 'done',
      list: { fetched_unix_s: 1e9, boards: [...BOARDS, { ...BOARDS[0]!, platform: bdshot.platform }] },
    })
    api.firmwareReleases.mockResolvedValue([bdshot])
    api.firmwareDownload.mockResolvedValue({ outcome: 'ready', file: file(bdshot) })
    const { firmware, wrapper } = await mountPage()
    firmware.pickedPlatform = bdshot.platform
    await flushPromises()
    await press(wrapper, 'firmware-download')
    expect(wrapper.get('[data-testid="firmware-ready"]').text()).toContain('CubeOrangePlus-bdshot')
    await press(wrapper, 'firmware-flash')
    expect(inDialog('flash-forBoard')!.textContent).toContain('CubeOrangePlus-bdshot')
  })

  it('keeps the checked file over a list update, unless its version changed', async () => {
    const { firmware, wrapper } = await mountPage()
    await press(wrapper, 'firmware-download')
    const update = () => ({ outcome: 'done', list: { fetched_unix_s: 2e9, boards: [...BOARDS] } })
    api.firmwareListUpdate.mockImplementation(() => Promise.resolve(update()))
    await press(wrapper, 'firmware-refresh-list')
    expect(firmware.file?.id).toBe(1)
    api.firmwareReleases.mockResolvedValue([release({ version: '4.7.5', git_sha: 'aaaaaaaa' })])
    await press(wrapper, 'firmware-refresh-list')
    expect(firmware.file).toBeNull()
  })

  it('does not change the board on Enter alone', async () => {
    const { firmware, wrapper } = await mountPage()
    firmware.pickedPlatform = 'MatekH743'
    await flushPromises()
    const field = wrapper.get('[data-testid="firmware-board-search"]')
    await field.trigger('click')
    await flushPromises()
    await field.trigger('keydown', { key: 'Enter' })
    expect(firmware.board?.platform).toBe('MatekH743')
    await field.trigger('click')
    await flushPromises()
    await field.trigger('keydown', { key: 'ArrowUp' })
    await field.trigger('keydown', { key: 'Enter' })
    expect(firmware.board?.platform).toBe('CubeOrangePlus')
  })

  it('names the recovery files only for the board at hand', async () => {
    const { firmware, wrapper } = await mountPage()
    const folder = 'firmware.ardupilot.org/Copter/stable/CubeOrangePlus/'
    expect(wrapper.text()).toContain(folder)
    firmware.source = 'file'
    await flushPromises()
    expect(wrapper.text()).not.toContain(folder)
    firmware.source = 'ardupilot'
    connect({ board_id: 1013 })
    await flushPromises()
    firmware.pickedPlatform = 'CubeOrangePlus'
    await flushPromises()
    expect(wrapper.text()).not.toContain(folder)
  })

  it('points at the OK button when a locked control is pressed', async () => {
    const { wrapper } = await mountPage()
    const scroll = vi.fn()
    Element.prototype.scrollIntoView = scroll
    const fieldset = wrapper.get('fieldset').element
    vi.spyOn(fieldset, 'getBoundingClientRect').mockReturnValue(new DOMRect(100, 100, 200, 50))
    const click = async (x: number) => {
      await wrapper.get('[data-testid="firmware-page"]').trigger('click', { clientX: x, clientY: 120 })
      await flushPromises()
    }
    await click(150)
    expect(scroll).not.toHaveBeenCalled()

    status({ state: 'done', dry_run: true, restarted: true, board: BOARD_FOUND })
    await flushPromises()
    await click(900)
    expect(scroll).not.toHaveBeenCalled()

    await click(150)
    const box = wrapper.get('[data-testid="flash-progress"]')
    expect(box.classes()).toContain('blink')
    expect(scroll).toHaveBeenCalledOnce()
    expect(document.activeElement).toBe(wrapper.get('[data-testid="flash-dismiss"]').element)
  })

  it('keeps the keyboard at the flash and speaks its steps', async () => {
    const { wrapper } = await mountPage()
    const spoken = wrapper.get('[role="status"]')
    expect(spoken.text()).toBe('')
    status({
      state: 'running',
      dry_run: false,
      stage: 'erasing',
      percent: null,
      replug: false,
      board: null,
      can_cancel: false,
    })
    await flushPromises()
    expect(spoken.text()).toBe('Erasing the old firmware')
    expect(document.activeElement?.getAttribute('data-testid')).toBe('flash-progress')
  })

  it.each([
    [
      'a board left without firmware',
      { state: 'failed', error: { kind: 'no_reply', stage: 'writing' }, erased: true, board: null },
      'bad',
      /no working firmware.*flash it once more/,
    ],
    [
      'a start that was not confirmed after a flash',
      { state: 'failed', error: { kind: 'start_unconfirmed' }, erased: true, board: null },
      'bad',
      /didn't confirm its start.*plug it in again/,
    ],
    [
      'a test run that needs a replug',
      { state: 'done', restarted: false, dry_run: true },
      'warn',
      /Test run passed.*plug it in again/,
    ],
  ])('leaves a toast with what to do after %s', async (_, end, tone, text) => {
    const { wrapper } = await mountPage()
    wrapper.unmount()
    vi.useFakeTimers()
    try {
      status({ state: 'running', dry_run: false } as FlashStatus)
      status({ dry_run: false, ...end } as FlashStatus)
      vi.advanceTimersByTime(60_000)
    } finally {
      vi.useRealTimers()
    }
    const [toast] = useToastStore().items
    expect(toast!.tone).toBe(tone)
    expect(`${toast!.title} ${toast!.description}`).toMatch(text)
  })
})
