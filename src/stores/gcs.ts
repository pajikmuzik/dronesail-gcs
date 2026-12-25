import { defineStore } from 'pinia'
import { computed, ref, shallowRef, watch } from 'vue'
import {
  addOutput as apiAddOutput,
  closeLink as apiCloseLink,
  emptySitlStatus,
  emptySnapshot,
  listSerialPorts,
  openLink as apiOpenLink,
  removeOutput as apiRemoveOutput,
  setPageStreams as apiSetPageStreams,
  startSitl as apiStartSitl,
  subscribeAttitude,
  subscribeGcs,
  subscribeMessages,
  subscribeSitl,
  type GcsSnapshot,
  type LinkRequest,
  type LinkType,
  type OutputConfig,
  type SerialPortInfo,
  type SitlStartRequest,
  type SitlStatus,
  type StreamGroup,
  type VehicleInfo,
} from '@/services/gcsApi'
import { errorMessage } from '@/services/settingsApi'
import { useSettingsStore } from '@/stores/settings'
import { useMessagesStore } from '@/stores/messages'
import { attitudeFeed } from '@/features/live/attitudeFeed'
import { useToastStore } from '@/ui/toasts'
import { i18n } from '@/i18n'

/** Overall connection state, as shown on the dock's Connect button. */
export type ConnectionSummary = 'none' | 'connecting' | 'connected' | 'degraded' | 'lost'

function linkTypeOf(config: LinkRequest['config']): LinkType | null {
  switch (config.kind) {
    case 'serial':
    case 'tcp':
      return config.kind
    case 'udp_listen':
    case 'udp_connect':
      return 'udp'
    case 'replay':
      return null
  }
}

/**
 * Links, vehicles and forwarding outputs, mirrored from the Rust core.
 * The core owns all state; this store only receives snapshots and sends
 * requests, and turns failures into toasts.
 */
export const useGcsStore = defineStore('gcs', () => {
  const snapshot = shallowRef<GcsSnapshot>(emptySnapshot())
  const serialPorts = ref<SerialPortInfo[]>([])
  const loadingPorts = ref(false)
  const started = ref(false)
  /** ArduPilot SITL build found on this computer, and simulators the GCS started. */
  const sitl = shallowRef<SitlStatus>(emptySitlStatus())

  const links = computed(() => snapshot.value.links)
  const vehicles = computed(() => snapshot.value.vehicles)
  const outputs = computed(() => snapshot.value.outputs)
  const warnings = computed(() => snapshot.value.warnings)
  const tlog = computed(() => snapshot.value.tlog)

  /**
   * The vehicle the UI talks to. Until multi-vehicle selection it is the first
   * one heard, and stays so until its link is closed: another vehicle that turns
   * up never takes its place under the pilot's hands (ADR 0025).
   */
  const activeVehicle = computed<VehicleInfo | null>((previous) => {
    const same = vehicles.value.find((v) => v.system_id === previous?.system_id)
    return same ?? vehicles.value[0] ?? null
  })
  watch(
    () => activeVehicle.value?.system_id ?? null,
    (systemId) => attitudeFeed.select(systemId),
    { immediate: true },
  )

  const summary = computed<ConnectionSummary>(() => {
    const all = links.value
    if (all.length === 0) return 'none'
    const connected = all.filter((l) => l.state === 'connected').length
    if (connected === all.length) return 'connected'
    if (connected > 0) return 'degraded'
    if (all.some((l) => l.state === 'link_lost' || l.state === 'reconnecting')) return 'lost'
    return 'connecting'
  })

  function fail(titleKey: string, error: unknown) {
    useToastStore().push({ tone: 'bad', title: i18n.global.t(titleKey), description: errorMessage(error) })
  }

  async function start() {
    if (started.value) return
    started.value = true
    try {
      await subscribeGcs((next) => (snapshot.value = next))
      await subscribeSitl(onSitlStatus)
      await subscribeAttitude((samples) => attitudeFeed.push(samples))
      const messages = useMessagesStore()
      await subscribeMessages((batch) => messages.ingest(batch))
    } catch (error) {
      started.value = false
      fail('connect.errors.subscribe', error)
    }
  }

  function onSitlStatus(next: SitlStatus) {
    const exit = next.last_exit
    if (exit && exit.seq !== sitl.value.last_exit?.seq) {
      useToastStore().push({
        tone: 'warn',
        title: i18n.global.t('connect.sitlStopped'),
        description: exit.message,
      })
    }
    sitl.value = next
  }

  /** The simulator behind a link, if the GCS started it. */
  function sitlForLink(linkId: number) {
    return sitl.value.running.find((r) => r.link_id === linkId) ?? null
  }

  async function startSitl(request: SitlStartRequest): Promise<boolean> {
    try {
      await apiStartSitl(request)
      rememberLinkType('sitl')
      return true
    } catch (error) {
      fail('connect.errors.sitl', error)
      return false
    }
  }

  async function refreshPorts() {
    loadingPorts.value = true
    try {
      serialPorts.value = await listSerialPorts()
    } catch (error) {
      fail('connect.errors.ports', error)
    } finally {
      loadingPorts.value = false
    }
  }

  /** The connection form starts on the type used last. */
  function rememberLinkType(type: LinkType | null) {
    const settings = useSettingsStore()
    if (type && settings.settings.last_link_type !== type) void settings.update({ last_link_type: type })
  }

  /** `type` is for a running simulator, which looks like any other TCP or UDP link. */
  async function openLink(request: LinkRequest, type = linkTypeOf(request.config)): Promise<boolean> {
    try {
      await apiOpenLink(request)
      rememberLinkType(type)
      return true
    } catch (error) {
      fail('connect.errors.open', error)
      return false
    }
  }

  async function closeLink(id: number) {
    try {
      await apiCloseLink(id)
    } catch (error) {
      fail('connect.errors.close', error)
    }
  }

  async function addOutput(config: OutputConfig): Promise<boolean> {
    try {
      await apiAddOutput(config)
      return true
    } catch (error) {
      fail('connect.errors.output', error)
      return false
    }
  }

  async function removeOutput(id: number) {
    try {
      await apiRemoveOutput(id)
    } catch (error) {
      fail('connect.errors.output', error)
    }
  }

  /** Saves a connection for one-click reuse (replacing one with the same name). */
  async function saveLink(name: string, request: LinkRequest) {
    const settings = useSettingsStore()
    const others = settings.settings.saved_links.filter((s) => s.name !== name)
    await settings.update({ saved_links: [...others, { name, request: { ...request, name } }] })
  }

  async function forgetLink(name: string) {
    const settings = useSettingsStore()
    await settings.update({ saved_links: settings.settings.saved_links.filter((s) => s.name !== name) })
  }

  /** Open pages per vehicle and message group; the group streams while any is open. */
  const streamHolds = new Map<string, number>()
  /** Holds whose last page just closed; "off" goes out unless re-held first. */
  const streamReleasing = new Set<string>()
  const STREAM_ERRORS: Record<StreamGroup, string> = {
    sensors: 'sensors.errors.streams',
    outputs: 'fc.motors.errors.streams',
    ranging: 'sensors.errors.streams',
    calibration: 'sensors.errors.streams',
  }

  async function sendPageStreams(systemId: number, group: StreamGroup, enabled: boolean) {
    try {
      await apiSetPageStreams(systemId, group, enabled)
    } catch (error) {
      fail(STREAM_ERRORS[group], error)
    }
  }

  /**
   * Keeps a vehicle's messages of one group coming until the returned
   * function is called. Several pages may hold them; the last release turns
   * them off one microtask later, so moving from one page to the next
   * (unmount and mount in the same render) does not switch them off and on.
   */
  function holdPageStreams(systemId: number, group: StreamGroup): () => void {
    const key = `${systemId}:${group}`
    const held = streamHolds.get(key) ?? 0
    streamHolds.set(key, held + 1)
    // Re-held before the pending "off": the streams never stopped.
    if (held === 0 && !streamReleasing.delete(key)) void sendPageStreams(systemId, group, true)
    let released = false
    return () => {
      if (released) return
      released = true
      const left = (streamHolds.get(key) ?? 1) - 1
      if (left > 0) {
        streamHolds.set(key, left)
      } else {
        streamHolds.delete(key)
        streamReleasing.add(key)
        queueMicrotask(() => {
          if (streamReleasing.delete(key)) void sendPageStreams(systemId, group, false)
        })
      }
    }
  }

  return {
    snapshot,
    serialPorts,
    loadingPorts,
    links,
    vehicles,
    outputs,
    warnings,
    tlog,
    sitl,
    sitlForLink,
    startSitl,
    activeVehicle,
    summary,
    start,
    refreshPorts,
    openLink,
    closeLink,
    addOutput,
    removeOutput,
    saveLink,
    forgetLink,
    holdPageStreams,
  }
})
