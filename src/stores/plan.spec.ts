import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { MissionItem, MissionResult, MissionType } from '@/services/gcsApi'
import { useToastStore } from '@/ui/toasts'
import { CMD } from '@/features/plan/missionCommands'
import { stripUid } from '@/features/plan/planModel'
import { telemetry, vehicle } from '@/test/gcsFixtures'
import { useGcsStore } from './gcs'
import { usePlanStore } from './plan'

const upload = vi.fn<(id: number, type: MissionType, items: MissionItem[]) => Promise<MissionResult>>()
const download = vi.fn<(id: number, type: MissionType) => Promise<MissionResult>>()
vi.mock('@/services/gcsApi', async (original) => ({
  ...(await original<typeof import('@/services/gcsApi')>()),
  missionUpload: (id: number, type: MissionType, items: MissionItem[]) => upload(id, type, items),
  missionDownload: (id: number, type: MissionType) => download(id, type),
}))

const A = { lat: 47.2, lon: 8.6 }
const B = { lat: 47.201, lon: 8.601 }

function withVehicle() {
  const gcs = useGcsStore()
  gcs.snapshot = {
    ...gcs.snapshot,
    vehicles: [
      vehicle({
        telemetry: telemetry({ home: { lat_deg: 47.1, lon_deg: 8.5, alt_msl_m: 230, age_ms: 0 } }),
      }),
    ],
  }
}

describe('plan store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    upload.mockReset()
    download.mockReset()
  })

  it('starts a mission with home and adds waypoints after the selection', () => {
    const plan = usePlanStore()
    plan.addPoint(A)
    const [home, first] = plan.doc.mission
    expect(home).toMatchObject({ lat_deg: A.lat, frame: 'amsl' })
    expect(first).toMatchObject({ command: CMD.WAYPOINT, lat_deg: A.lat, alt_m: 30, frame: 'relative' })
    plan.addPoint(B)
    plan.select(first!.uid)
    plan.addPoint({ lat: 47.5, lon: 8.5 })
    expect(plan.doc.mission.map((i) => i.lat_deg)).toEqual([A.lat, A.lat, 47.5, B.lat])
  })

  it('takes home from the vehicle when it knows it', () => {
    withVehicle()
    const plan = usePlanStore()
    plan.addPoint(A)
    expect(plan.doc.mission[0]).toMatchObject({ lat_deg: 47.1, alt_m: 230 })
  })

  it('undoes and redoes edits, a drag as one step', () => {
    const plan = usePlanStore()
    plan.addPoint(A)
    const uid = plan.doc.mission[1]!.uid
    plan.beginDrag()
    plan.moveLive(uid, { lat: 47.3, lon: 8.7 })
    plan.moveLive(uid, B)
    expect(plan.canUndo).toBe(true)
    plan.undo()
    expect(plan.doc.mission[1]!.lat_deg).toBe(A.lat)
    plan.redo()
    expect(plan.doc.mission[1]!.lat_deg).toBe(B.lat)
    plan.undo()
    plan.undo()
    expect(plan.doc.mission).toHaveLength(0)
    expect(plan.canUndo).toBe(false)
  })

  it('keeps home while other items exist and changes commands in place', () => {
    const plan = usePlanStore()
    plan.addPoint(A)
    plan.remove(plan.doc.mission[0]!.uid)
    expect(plan.doc.mission).toHaveLength(2)
    const uid = plan.doc.mission[1]!.uid
    plan.setCommand(uid, CMD.LOITER_TIME)
    expect(plan.doc.mission[1]).toMatchObject({ command: CMD.LOITER_TIME, lat_deg: A.lat, param1: 0 })
    plan.setCommand(uid, CMD.RETURN_TO_LAUNCH)
    expect(plan.doc.mission[1]).toMatchObject({ frame: 'mission', lat_deg: 0 })
  })

  it('writes, remembers what the vehicle holds and reports stored differences', async () => {
    withVehicle()
    const plan = usePlanStore()
    plan.addPoint(A)
    const sent = plan.doc.mission.map(stripUid)
    upload.mockResolvedValue({
      outcome: 'done',
      items: sent,
      differences: [{ seq: 1, param: 1, sent: 2.5, stored: 2 }],
    })
    expect(await plan.write('mission')).toBe(true)
    expect(upload).toHaveBeenCalledWith(1, 'mission', sent)
    expect(plan.matchesVehicle('mission')).toBe(true)
    expect(useToastStore().items[0]).toMatchObject({ tone: 'warn', description: 'item 1 param 1: 2.50 → 2' })
    plan.addPoint(B)
    expect(plan.matchesVehicle('mission')).toBe(false)
  })

  it('reads a list into the editor and explains failures', async () => {
    withVehicle()
    const plan = usePlanStore()
    download.mockResolvedValueOnce({ outcome: 'failed', error: { kind: 'timed_out', seq: 3 } })
    expect(await plan.read('fence')).toBe(false)
    expect(useToastStore().items[0]?.description).toBe('The vehicle stopped answering at item 3.')
    const vertex: MissionItem = {
      command: CMD.FENCE_POLYGON_INCLUSION,
      frame: 'amsl',
      param1: 3,
      param2: 0,
      param3: 0,
      param4: 0,
      lat_deg: 49,
      lon_deg: 16,
      alt_m: 0,
      autocontinue: true,
    }
    download.mockResolvedValueOnce({ outcome: 'done', items: [vertex, vertex, vertex], differences: [] })
    expect(await plan.read('fence')).toBe(true)
    expect(plan.doc.fence).toHaveLength(3)
    expect(plan.matchesVehicle('fence')).toBe(true)
    plan.undo()
    expect(plan.doc.fence).toHaveLength(0)
  })

  it('says so when a write meets another transfer, and forgets the list after a failed one', async () => {
    withVehicle()
    const plan = usePlanStore()
    plan.addPoint(A)
    plan.transfer = { type: 'mission', kind: 'read' }
    expect(await plan.write('mission')).toBe(false)
    expect(upload).not.toHaveBeenCalled()
    expect(useToastStore().items.at(-1)).toMatchObject({ tone: 'bad' })
    plan.transfer = null
    upload.mockResolvedValue({ outcome: 'done', items: [], differences: [] })
    await plan.write('mission')
    expect(plan.vehicleList('mission')).toHaveLength(2)
    upload.mockResolvedValue({ outcome: 'failed', error: { kind: 'verify_item', seq: 1 } })
    await plan.write('mission')
    expect(plan.vehicleList('mission')).toBeNull()
  })

  it('needs a vehicle to transfer', async () => {
    expect(await usePlanStore().write('mission')).toBe(false)
    expect(upload).not.toHaveBeenCalled()
  })

  it('loads the lists a file holds and keeps the others', () => {
    const plan = usePlanStore()
    plan.addPoint(A)
    plan.loadPlan({ mission: null, fence: null, rally: [stripUid(plan.doc.mission[1]!)] })
    expect(plan.doc.mission).toHaveLength(2)
    expect(plan.doc.rally).toHaveLength(1)
    expect(plan.activeList).toBe('rally')
  })

  it('edits a polygon while drawing it: move and remove pins', () => {
    const plan = usePlanStore()
    plan.activeList = 'fence'
    plan.setTool('polygon_in')
    for (const at of [A, B, { lat: 47.202, lon: 8.6 }, { lat: 47.203, lon: 8.599 }]) plan.mapClick(at)
    plan.moveDraftPoint(1, { lat: 47.5, lon: 8.5 })
    plan.removeDraftPoint(3)
    expect(plan.draft).toEqual([A, { lat: 47.5, lon: 8.5 }, { lat: 47.202, lon: 8.6 }])
    expect(plan.finishPolygon()).toBe(true)
    expect(plan.doc.fence.map((v) => v.param1)).toEqual([3, 3, 3])
  })

  it('adds and removes fence vertices, keeping every vertex count right', () => {
    const plan = usePlanStore()
    plan.activeList = 'fence'
    plan.setTool('polygon_out')
    for (const at of [A, B, { lat: 47.2, lon: 8.601 }]) plan.mapClick(at)
    plan.finishPolygon()
    const [first, second] = plan.doc.fence
    const added = plan.insertFenceVertex(first!.uid)
    expect(plan.doc.fence).toHaveLength(4)
    expect(plan.doc.fence.every((v) => v.param1 === 4 && v.command === CMD.FENCE_POLYGON_EXCLUSION)).toBe(
      true,
    )
    expect(plan.doc.fence[1]).toMatchObject({
      uid: added,
      lat_deg: (A.lat + B.lat) / 2,
      lon_deg: (A.lon + B.lon) / 2,
    })
    expect(plan.selected).toBe(added)
    plan.removeFence(second!.uid)
    expect(plan.doc.fence.map((v) => v.param1)).toEqual([3, 3, 3])
    // Below three vertices the polygon goes as a whole.
    plan.removeFence(first!.uid)
    expect(plan.doc.fence).toHaveLength(0)
    plan.undo()
    expect(plan.doc.fence).toHaveLength(3)
  })
})
