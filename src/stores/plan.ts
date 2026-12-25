import { defineStore } from 'pinia'
import { computed, reactive, ref, shallowRef } from 'vue'
import {
  missionCancel,
  missionDownload,
  missionUpload,
  planExport,
  planImport,
  type MissionError,
  type MissionFrame,
  type MissionItem,
  type MissionType,
  type PlanFile,
  type PlanFileFormat,
  type StoredDifference,
} from '@/services/gcsApi'
import { errorMessage } from '@/services/settingsApi'
import { familyOf, type Family } from '@/features/live/liveLayout'
import { CMD, commandDef, isNav, placementOf } from '@/features/plan/missionCommands'
import { distanceM, type LatLon } from '@/features/plan/geo'
import { surveyPath } from '@/features/plan/survey'
import {
  History,
  emptyDoc,
  fenceCircle,
  fenceFromShapes,
  fenceShapes,
  fenceReturn,
  fenceVertex,
  homeItem,
  insertAt,
  makeItem,
  moveTo,
  rallyPoint,
  removeUids,
  sameItems,
  stripUid,
  updateItem,
  withList,
  withUid,
  type PlanDoc,
  type PlanItem,
  type FenceShape,
} from '@/features/plan/planModel'
import { useGcsStore } from '@/stores/gcs'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/** Cruise speeds for the time estimate, from ArduPilot's defaults (WPNAV_SPEED, AIRSPEED_CRUISE, WP_SPEED). */
export const DEFAULT_CRUISE_MPS: Record<Family, number> = { copter: 10, plane: 22, quad_plane: 22, rover: 2 }
export const DEFAULT_ALTITUDE_M = 30

export type TransferKind = 'read' | 'write'

/** What a click on the map does in Plan. */
export type PlanTool =
  | 'point' // mission waypoint or rally point
  | 'polygon_in' // fence keep-in polygon (drawn vertex by vertex)
  | 'polygon_out' // fence keep-out polygon
  | 'circle_in' // fence keep-in circle
  | 'circle_out' // fence keep-out circle
  | 'return' // fence return point
  | 'survey' // survey area polygon

/** Radius of a new fence circle; edited afterwards. */
export const DEFAULT_CIRCLE_RADIUS_M = 50

/** What the vehicle holds, as last read or written by this app. */
export interface VehicleLists {
  systemId: number
  lists: Partial<Record<MissionType, MissionItem[]>>
}

const LIST_TYPES: MissionType[] = ['mission', 'fence', 'rally']

/**
 * The plan being edited (mission, fence, rally) with undo/redo, and its
 * transfers to and from the vehicle and files. Every edit goes through
 * `change`, so it can be undone; a drag records once at its start.
 */
export const usePlanStore = defineStore('plan', () => {
  const t = i18n.global.t
  const gcs = useGcsStore()

  const doc = shallowRef<PlanDoc>(emptyDoc())
  const activeList = ref<MissionType>('mission')
  const selected = ref<number | null>(null)
  const history = new History<PlanDoc>()
  /** Bumped on every history change, so `canUndo`/`canRedo` stay reactive. */
  const historyVersion = ref(0)
  const defaults = reactive({ altitudeM: DEFAULT_ALTITUDE_M, frame: 'relative' as MissionFrame })
  const cruiseSpeedMps = reactive<Record<Family, number>>({ ...DEFAULT_CRUISE_MPS })
  /** Flight time a full battery gives; `null` until the pilot enters it. */
  const enduranceMin = ref<number | null>(null)
  const onVehicle = shallowRef<VehicleLists | null>(null)
  const transfer = ref<{ type: MissionType; kind: TransferKind } | null>(null)
  const lastDifferences = shallowRef<StoredDifference[]>([])
  const fileName = ref<string | null>(null)
  const tool = ref<PlanTool>('point')
  /** A polygon being drawn (fence or survey area). */
  const draft = ref<LatLon[]>([])
  const survey = reactive({ spacingM: 20, angleDeg: 0, overshootM: 10, altitudeM: DEFAULT_ALTITUDE_M })
  const surveyPreview = computed(() => (tool.value === 'survey' ? surveyPath(draft.value, survey) : []))

  const vehicle = computed(() => gcs.activeVehicle)
  const family = computed<Family>(() => familyOf(vehicle.value?.class))
  const items = computed(() => doc.value[activeList.value])
  const selectedItem = computed(() => items.value.find((i) => i.uid === selected.value) ?? null)
  const canUndo = computed(() => historyVersion.value >= 0 && history.canUndo)
  const canRedo = computed(() => historyVersion.value >= 0 && history.canRedo)

  // ---- editing -------------------------------------------------------

  function change(next: PlanDoc) {
    history.record(doc.value)
    historyVersion.value++
    doc.value = next
  }

  function setList(type: MissionType, list: PlanItem[]) {
    change(withList(doc.value, type, list))
  }

  /** Records the state before a drag; `moveLive` then edits without recording. */
  function beginDrag() {
    history.record(doc.value)
    historyVersion.value++
  }

  function moveLive(uid: number, at: LatLon, type: MissionType = activeList.value) {
    doc.value = withList(
      doc.value,
      type,
      updateItem(doc.value[type], uid, { lat_deg: at.lat, lon_deg: at.lon }),
    )
  }

  function undo() {
    const previous = history.undo(doc.value)
    if (previous) {
      doc.value = previous
      historyVersion.value++
    }
  }

  function redo() {
    const next = history.redo(doc.value)
    if (next) {
      doc.value = next
      historyVersion.value++
    }
  }

  function select(uid: number | null) {
    selected.value = uid
  }

  /** Where a new mission item goes: after the selection, else at the end. */
  function insertIndex(list: PlanItem[]): number {
    const i = list.findIndex((x) => x.uid === selected.value)
    return i >= 0 ? Math.max(1, i + 1) : list.length
  }

  /** Altitude and frame of the nearest positioned item before `index`, else the defaults. */
  function altitudeBefore(list: PlanItem[], index: number): { alt: number; frame: MissionFrame } {
    for (let i = Math.min(index, list.length) - 1; i >= 1; i--) {
      const item = list[i]!
      if (placementOf(item.command, item.lat_deg, item.lon_deg) !== 'none' && item.frame !== 'mission') {
        return { alt: item.alt_m, frame: item.frame }
      }
    }
    return { alt: defaults.altitudeM, frame: defaults.frame }
  }

  /** The mission with a home item: the vehicle's home if known, else `at`. */
  function withHome(list: PlanItem[], at: LatLon): PlanItem[] {
    if (list.length > 0) return list
    const home = vehicle.value?.telemetry.home
    const known = home ? toLatLon(home) : null
    return [withUid(homeItem(known ?? at, (known && home?.alt_msl_m) || 0))]
  }

  /** Adds a mission item; `at` is used if the command has a position. Returns its id. */
  function addMissionItem(command: number, at: LatLon | null): number {
    const anchor =
      at ?? (vehicle.value?.telemetry.position ? toLatLon(vehicle.value.telemetry.position) : null)
    let list = doc.value.mission
    if (list.length === 0) {
      if (!anchor) return -1
      list = withHome(list, anchor)
    }
    const index = insertIndex(list)
    const { alt, frame } = altitudeBefore(list, index)
    const item = withUid(makeItem(command, at, alt, frame))
    setList('mission', insertAt(list, index, item))
    selected.value = item.uid
    return item.uid
  }

  /** A map click in the editor: a waypoint, or a rally point. */
  function addPoint(at: LatLon) {
    if (activeList.value === 'rally') {
      const item = withUid(rallyPoint(at, defaults.altitudeM))
      setList('rally', [...doc.value.rally, item])
      selected.value = item.uid
    } else if (activeList.value === 'mission') {
      addMissionItem(CMD.WAYPOINT, at)
    }
  }

  /** Inserts an item after the selection; positioned commands start at the selection's place. */
  function insertCommand(command: number) {
    const list = doc.value.mission
    const near = [...list.slice(0, insertIndex(list))]
      .reverse()
      .find((i) => i.lat_deg !== 0 || i.lon_deg !== 0)
    addMissionItem(command, near ? { lat: near.lat_deg, lon: near.lon_deg } : null)
  }

  function update(uid: number, patch: Partial<MissionItem>, type: MissionType = activeList.value) {
    setList(type, updateItem(doc.value[type], uid, patch))
  }

  /** Changes an item's command, keeping its place and taking the new command's defaults. */
  function setCommand(uid: number, command: number) {
    const item = doc.value.mission.find((i) => i.uid === uid)
    if (!item) return
    const at = item.lat_deg !== 0 || item.lon_deg !== 0 ? { lat: item.lat_deg, lon: item.lon_deg } : null
    const fresh = makeItem(command, at, item.alt_m, item.frame === 'mission' ? defaults.frame : item.frame)
    if (commandDef(command)?.placement === 'point' && !at) {
      const before = doc.value.mission.slice(0, doc.value.mission.indexOf(item)).reverse()
      const near = before.find((i) => i.lat_deg !== 0 || i.lon_deg !== 0)
      if (near) Object.assign(fresh, { lat_deg: near.lat_deg, lon_deg: near.lon_deg })
    }
    update(uid, fresh, 'mission')
  }

  function remove(uid: number, type: MissionType = activeList.value) {
    const list = doc.value[type]
    // Home stays while other items need it.
    if (type === 'mission' && list[0]?.uid === uid && list.length > 1) return
    setList(type, type === 'mission' ? removeUids(list, new Set([uid])) : list.filter((i) => i.uid !== uid))
    if (selected.value === uid) selected.value = null
  }

  /**
   * Removes a fence vertex; a polygon left with fewer than three vertices
   * goes as a whole (ArduPilot needs three). `whole` removes the entire shape.
   */
  function removeFence(uid: number, whole = false) {
    const shapes = fenceShapes(doc.value.fence).flatMap<FenceShape>((s) => {
      if (s.kind !== 'polygon') return s.item.uid === uid ? [] : [s]
      if (!s.items.some((v) => v.uid === uid)) return [s]
      const rest = s.items.filter((v) => v.uid !== uid)
      return whole || rest.length < 3 ? [] : [{ ...s, items: rest }]
    })
    setList('fence', fenceFromShapes(shapes))
    if (selected.value === uid || whole) selected.value = null
  }

  function moveBy(uid: number, delta: number) {
    const list = doc.value.mission
    const from = list.findIndex((i) => i.uid === uid)
    const to = from + delta
    if (from < 1 || to < 1 || to >= list.length) return
    setList('mission', moveTo(list, uid, to))
  }

  function clear(type: MissionType = activeList.value) {
    if (doc.value[type].length === 0) return
    setList(type, [])
    selected.value = null
  }

  /** Replaces whole lists (survey, fence tools); one undo step. */
  function replaceList(type: MissionType, list: PlanItem[]) {
    setList(type, list)
  }

  // ---- map tools -----------------------------------------------------

  function setTool(next: PlanTool) {
    tool.value = next
    draft.value = []
  }

  /** A click on the map in Plan. */
  function mapClick(at: LatLon) {
    switch (tool.value) {
      case 'point':
        addPoint(at)
        return
      case 'polygon_in':
      case 'polygon_out':
      case 'survey':
        draft.value = [...draft.value, at]
        return
      case 'circle_in':
      case 'circle_out': {
        const item = withUid(fenceCircle(tool.value === 'circle_in', at, DEFAULT_CIRCLE_RADIUS_M))
        setList('fence', [...doc.value.fence, item])
        selected.value = item.uid
        tool.value = 'point'
        return
      }
      case 'return': {
        const item = withUid(fenceReturn(at))
        const others = doc.value.fence.filter((i) => i.command !== CMD.FENCE_RETURN_POINT)
        setList('fence', [item, ...others])
        selected.value = item.uid
        tool.value = 'point'
        return
      }
    }
  }

  function undoDraftPoint() {
    draft.value = draft.value.slice(0, -1)
  }

  /** Moves a point of the shape being drawn (pin dragged or typed). */
  function moveDraftPoint(index: number, at: LatLon) {
    if (index < 0 || index >= draft.value.length) return
    draft.value = draft.value.map((p, i) => (i === index ? at : p))
  }

  function removeDraftPoint(index: number) {
    draft.value = draft.value.filter((_, i) => i !== index)
  }

  /**
   * Adds a vertex to a fence polygon halfway between `afterUid` and the next
   * vertex (wrapping to the first). Selects the new vertex; one undo step.
   */
  function insertFenceVertex(afterUid: number): number | null {
    const shapes = fenceShapes(doc.value.fence)
    let added: PlanItem | null = null
    const next = shapes.map((s) => {
      if (s.kind !== 'polygon') return s
      const i = s.items.findIndex((v) => v.uid === afterUid)
      if (i < 0) return s
      const a = s.items[i]!
      const b = s.items[(i + 1) % s.items.length]!
      added = withUid({
        ...stripUid(a),
        lat_deg: (a.lat_deg + b.lat_deg) / 2,
        lon_deg: (a.lon_deg + b.lon_deg) / 2,
      })
      return { ...s, items: [...s.items.slice(0, i + 1), added, ...s.items.slice(i + 1)] }
    })
    if (!added) return null
    setList('fence', fenceFromShapes(next))
    selected.value = (added as PlanItem).uid
    return selected.value
  }

  /** Adds the drawn fence polygon (three vertices at least). */
  function finishPolygon(): boolean {
    if (draft.value.length < 3 || (tool.value !== 'polygon_in' && tool.value !== 'polygon_out')) return false
    const inclusion = tool.value === 'polygon_in'
    const count = draft.value.length
    const vertices = draft.value.map((at) => withUid(fenceVertex(inclusion, at, count)))
    setList('fence', [...doc.value.fence, ...vertices])
    selected.value = vertices[0]?.uid ?? null
    setTool('point')
    return true
  }

  /** Inserts the survey path as waypoints after the selection; one undo step. */
  function addSurvey(): number {
    const path = surveyPreview.value
    if (path.length === 0) return 0
    const first = path[0]!
    let list = withHome(doc.value.mission, first)
    let index = insertIndex(list)
    for (const at of path) {
      list = insertAt(list, index++, withUid(makeItem(CMD.WAYPOINT, at, survey.altitudeM, defaults.frame)))
    }
    setList('mission', list)
    selected.value = list[index - 1]?.uid ?? null
    setTool('point')
    return path.length
  }

  /** Length of the drawn survey path, for the panel. */
  const surveyLengthM = computed(() =>
    surveyPreview.value.reduce((sum, p, i, all) => (i === 0 ? 0 : sum + distanceM(all[i - 1]!, p)), 0),
  )

  // ---- vehicle -------------------------------------------------------

  /** Whether the list equals what the vehicle holds, as far as this app knows. */
  function matchesVehicle(type: MissionType): boolean | null {
    const known = onVehicle.value
    const id = vehicle.value?.system_id
    if (!known || known.systemId !== id) return null
    const list = known.lists[type]
    if (!list) return null
    const mine = doc.value[type].map(stripUid)
    // The vehicle replaces home with its own.
    return type === 'mission' ? sameItems(mine.slice(1), list.slice(1)) : sameItems(mine, list)
  }

  function remember(systemId: number, type: MissionType, list: MissionItem[]) {
    const known = onVehicle.value?.systemId === systemId ? onVehicle.value.lists : {}
    onVehicle.value = { systemId, lists: { ...known, [type]: list } }
  }

  /** After a failed write nobody knows what the vehicle holds. */
  function forget(systemId: number, type: MissionType) {
    const known = onVehicle.value
    if (known?.systemId !== systemId) return
    onVehicle.value = { systemId, lists: { ...known.lists, [type]: undefined } }
  }

  function transferError(error: MissionError): string {
    switch (error.kind) {
      case 'timed_out':
        return error.seq === null
          ? t('plan.error.timed_out')
          : t('plan.error.timed_out_item', { seq: error.seq })
      case 'rejected':
        return error.result.kind === 'invalid_param'
          ? t('plan.rejection.invalid_param', { param: error.result.param })
          : t(`plan.rejection.${error.result.kind}`)
      case 'verify_count':
        return t('plan.error.verify_count', { uploaded: error.uploaded, read: error.read })
      case 'verify_item':
        return t('plan.error.verify_item', { seq: error.seq })
      case 'missing_param':
        return t('plan.error.missing_param', { seq: error.seq, param: error.param })
      case 'unknown_command':
        return t('plan.error.unknown_command', { seq: error.seq, command: error.command })
      default:
        return t(`plan.error.${error.kind}`)
    }
  }

  /** Reads a list from the vehicle into the editor. */
  async function read(type: MissionType = activeList.value): Promise<boolean> {
    const v = vehicle.value
    if (!v || transfer.value) return false
    const toasts = useToastStore()
    const what = t(`plan.lists.${type}`)
    transfer.value = { type, kind: 'read' }
    try {
      const result = await missionDownload(v.system_id, type)
      if (result.outcome === 'failed') {
        toasts.push({
          tone: 'bad',
          title: t('plan.toast.readFailed', { what }),
          description: transferError(result.error),
        })
        return false
      }
      remember(v.system_id, type, result.items)
      setList(type, result.items.map(withUid))
      selected.value = null
      const count = type === 'mission' ? Math.max(0, result.items.length - 1) : result.items.length
      toasts.push({ tone: 'ok', title: t('plan.toast.read', { what, count }) })
      return true
    } catch (error) {
      toasts.push({
        tone: 'bad',
        title: t('plan.toast.readFailed', { what }),
        description: errorMessage(error),
      })
      return false
    } finally {
      transfer.value = null
    }
  }

  /** Writes a list to the vehicle and verifies it by reading it back. */
  async function write(type: MissionType = activeList.value): Promise<boolean> {
    const v = vehicle.value
    if (!v) return false
    const toasts = useToastStore()
    const what = t(`plan.lists.${type}`)
    if (transfer.value) {
      // A read in the background can start while the pilot confirms.
      toasts.push({
        tone: 'bad',
        title: t('plan.toast.writeFailed', { what }),
        description: transferError({ kind: 'busy' }),
      })
      return false
    }
    const items = doc.value[type].map(stripUid)
    transfer.value = { type, kind: 'write' }
    try {
      const result = await missionUpload(v.system_id, type, items)
      if (result.outcome === 'failed') {
        forget(v.system_id, type)
        toasts.push({
          tone: 'bad',
          title: t('plan.toast.writeFailed', { what }),
          description: transferError(result.error),
        })
        return false
      }
      // Remember what was sent: the read-back only differs in packed params
      // (listed below) and, for a mission, the vehicle's own home.
      remember(v.system_id, type, items)
      lastDifferences.value = result.differences
      const count = type === 'mission' ? Math.max(0, items.length - 1) : items.length
      if (result.differences.length > 0) {
        toasts.push({
          tone: 'warn',
          title: t('plan.toast.writtenWithDifferences', { what, count }),
          description: result.differences
            .slice(0, 4)
            .map((d) =>
              t('plan.toast.difference', {
                seq: d.seq,
                param: d.param,
                sent: formatNumber(d.sent),
                stored: formatNumber(d.stored),
              }),
            )
            .join(' · '),
        })
      } else {
        toasts.push({ tone: 'ok', title: t('plan.toast.written', { what, count }) })
      }
      return true
    } catch (error) {
      forget(v.system_id, type)
      toasts.push({
        tone: 'bad',
        title: t('plan.toast.writeFailed', { what }),
        description: errorMessage(error),
      })
      return false
    } finally {
      transfer.value = null
    }
  }

  /**
   * Reads a list from the vehicle without touching the editor, so Live can
   * show the vehicle's mission. Quiet: a failure is only logged.
   */
  async function syncFromVehicle(type: MissionType = 'mission'): Promise<boolean> {
    const v = vehicle.value
    if (!v || transfer.value) return false
    transfer.value = { type, kind: 'read' }
    try {
      const result = await missionDownload(v.system_id, type)
      if (result.outcome === 'done') {
        remember(v.system_id, type, result.items)
        return true
      }
      console.warn('background mission read', result.error)
    } catch (error) {
      console.warn('background mission read', error)
    } finally {
      transfer.value = null
    }
    return false
  }

  /** The vehicle's list as last read or written, for the active vehicle. */
  function vehicleList(type: MissionType): MissionItem[] | null {
    const known = onVehicle.value
    return known && known.systemId === vehicle.value?.system_id ? (known.lists[type] ?? null) : null
  }

  async function cancelTransfer() {
    const v = vehicle.value
    if (v && transfer.value) await missionCancel(v.system_id)
  }

  // ---- files ---------------------------------------------------------

  /** Loads the lists a file holds; the others stay. One undo step. */
  function loadPlan(plan: PlanFile) {
    let next = doc.value
    for (const type of LIST_TYPES) {
      const list = plan[type]
      if (list) next = withList(next, type, list.map(withUid))
    }
    change(next)
    selected.value = null
    const first = LIST_TYPES.find((type) => plan[type])
    if (first) activeList.value = first
  }

  async function importFile(): Promise<void> {
    const toasts = useToastStore()
    try {
      const result = await planImport(t('plan.file.importTitle'), t('plan.file.filterName'))
      if (result.outcome === 'cancelled') return
      if (result.outcome === 'failed') {
        const e = result.error
        const detail =
          e.kind === 'bad_line'
            ? t('plan.fileError.bad_line', { line: e.line })
            : e.kind === 'unsupported_frame'
              ? t('plan.fileError.unsupported_frame', { frame: e.frame })
              : e.kind === 'bad_json'
                ? t('plan.fileError.bad_json', { message: e.message })
                : t(`plan.fileError.${e.kind}`)
        toasts.push({
          tone: 'bad',
          title: t('plan.toast.importFailed', { file: result.file_name }),
          description: detail,
        })
        return
      }
      loadPlan(result.plan)
      fileName.value = result.file_name
      toasts.push({ tone: 'ok', title: t('plan.toast.imported', { file: result.file_name }) })
    } catch (error) {
      toasts.push({
        tone: 'bad',
        title: t('plan.toast.importFailed', { file: '' }),
        description: errorMessage(error),
      })
    }
  }

  async function exportFile(format: PlanFileFormat): Promise<void> {
    const toasts = useToastStore()
    const plan = {
      mission: doc.value.mission.map(stripUid),
      fence: doc.value.fence.map(stripUid),
      rally: doc.value.rally.map(stripUid),
    }
    try {
      const stem = fileName.value?.replace(/\.[^.]+$/, '') ?? t(`plan.file.defaultName.${activeList.value}`)
      const name = await planExport({
        plan,
        format,
        mission_type: activeList.value,
        title: t('plan.file.exportTitle'),
        file_stem: stem,
      })
      if (name) toasts.push({ tone: 'ok', title: t('plan.toast.exported', { file: name }) })
    } catch (error) {
      toasts.push({ tone: 'bad', title: t('plan.toast.exportFailed'), description: errorMessage(error) })
    }
  }

  /** Mission items that make the vehicle move (home excluded). */
  const navCount = computed(() => doc.value.mission.slice(1).filter((i) => isNav(i.command)).length)

  return {
    doc,
    activeList,
    selected,
    selectedItem,
    items,
    defaults,
    cruiseSpeedMps,
    enduranceMin,
    onVehicle,
    transfer,
    lastDifferences,
    fileName,
    tool,
    draft,
    survey,
    surveyPreview,
    surveyLengthM,
    family,
    canUndo,
    canRedo,
    navCount,
    select,
    beginDrag,
    moveLive,
    undo,
    redo,
    addPoint,
    addMissionItem,
    insertCommand,
    update,
    setCommand,
    remove,
    removeFence,
    moveBy,
    clear,
    replaceList,
    setTool,
    mapClick,
    undoDraftPoint,
    moveDraftPoint,
    removeDraftPoint,
    insertFenceVertex,
    finishPolygon,
    addSurvey,
    matchesVehicle,
    syncFromVehicle,
    vehicleList,
    read,
    write,
    cancelTransfer,
    loadPlan,
    importFile,
    exportFile,
  }
})

function toLatLon(p: { lat_deg: number | null; lon_deg: number | null }): LatLon | null {
  return p.lat_deg === null || p.lon_deg === null ? null : { lat: p.lat_deg, lon: p.lon_deg }
}

function formatNumber(v: number | null): string {
  if (v === null) return '—'
  return Number.isInteger(v) ? String(v) : v.toFixed(2)
}
