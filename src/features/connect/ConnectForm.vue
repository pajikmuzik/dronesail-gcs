<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Cable, Cpu, Network, RefreshCw, Server } from '@lucide/vue'
import {
  AppButton,
  IconButton,
  NumberField,
  SegmentedControl,
  SelectField,
  SwitchField,
  TextField,
} from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import { useSettingsStore } from '@/stores/settings'
import type { LinkConfig, LinkRequest, LinkType, SitlVehicle } from '@/services/gcsApi'
import { linkConfigName } from './linkText'

/** The "new connection" form: builds a `LinkRequest` and opens or saves it. */
type UdpMode = 'listen' | 'connect'
type SitlPreset = 'tcp-5760' | 'udp-14550'
type SitlMode = 'running' | 'start'

const props = withDefaults(
  defineProps<{
    submitLabel?: string
    /** Offers only this type, and no saving (the first-run guide). */
    type?: LinkType
  }>(),
  { submitLabel: undefined, type: undefined },
)
const { t } = useI18n()
const gcs = useGcsStore()
const settings = useSettingsStore()

// Starts on the type of the last connection, also one made elsewhere while
// this form stays open.
const linkType = ref<LinkType>('tcp')
watch(
  () => props.type ?? settings.settings.last_link_type,
  (type) => {
    if (type) linkType.value = type
  },
  { immediate: true },
)
const linkTypes = computed(() => [
  { value: 'serial' as const, label: t('connect.type.serial'), icon: Cable },
  { value: 'udp' as const, label: t('connect.type.udp'), icon: Network },
  { value: 'tcp' as const, label: t('connect.type.tcp'), icon: Server },
  { value: 'sitl' as const, label: t('connect.type.sitl'), icon: Cpu },
])

/** Common baud rates; 57600 is the SiK/RFD900 default, 115200 typical for USB. */
const bauds = ['57600', '115200', '230400', '460800', '921600'] as const
type Baud = (typeof bauds)[number]
const serialPort = ref<string | undefined>(undefined)
const baud = ref<Baud | undefined>('57600')

const udpMode = ref<UdpMode>('listen')
const udpModes = computed(() => [
  { value: 'listen' as const, label: t('connect.udpMode.listen') },
  { value: 'connect' as const, label: t('connect.udpMode.connect') },
])
const udpListenPort = ref<number | null>(14550)
const udpHost = ref('')
const udpRemotePort = ref<number | null>(14550)

const tcpHost = ref('127.0.0.1')
const tcpPort = ref<number | null>(5760)

const sitlPreset = ref<SitlPreset | undefined>('tcp-5760')
const sitlPresets = computed(() => [
  { value: 'tcp-5760' as const, label: t('connect.sitl.tcp5760') },
  { value: 'udp-14550' as const, label: t('connect.sitl.udp14550') },
])

/** Start a new simulator on this computer, or connect to one already running. */
const sitlMode = ref<SitlMode>('start')
const sitlModes = computed(() => [
  { value: 'running' as const, label: t('connect.sitlMode.running') },
  { value: 'start' as const, label: t('connect.sitlMode.start') },
])
const sitlVehicle = ref<SitlVehicle | undefined>(undefined)
const sitlVehicleOptions = computed(() =>
  gcs.sitl.available.map((v) => ({ value: v, label: t(`connect.sitlVehicles.${v}`) })),
)
// Keep a valid choice as builds appear or disappear (Copter first when built).
watch(
  () => gcs.sitl.available,
  (available) => {
    if (!sitlVehicle.value || !available.includes(sitlVehicle.value)) sitlVehicle.value = available[0]
  },
  { immediate: true },
)
const sitlWipe = ref(false)
const sitlHint = computed(() => {
  if (sitlMode.value === 'running') return t('connect.sitlHint')
  const dir = gcs.sitl.ardupilot_dir
  return dir ? t('connect.sitlStartHint', { dir }) : t('connect.sitlNotFoundHint')
})
/** True when the submit button starts a simulator instead of opening a link. */
const startsSitl = computed(() => linkType.value === 'sitl' && sitlMode.value === 'start')

const lowBandwidth = ref(false)

/** All panels sit in the same grid cell; only the active one is visible. */
function panelClass(type: LinkType) {
  return ['flex flex-col gap-2 [grid-area:1/1]', { invisible: linkType.value !== type }]
}
const busy = ref(false)

const portOptions = computed(() =>
  gcs.serialPorts.map((p) => ({
    value: p.name,
    label: p.hint ? `${p.name} — ${t(`connect.portHint.${p.hint}`)}` : p.name,
  })),
)

watch(
  linkType,
  (type) => {
    if (type === 'serial') void refreshPorts()
  },
  { immediate: true },
)

async function refreshPorts() {
  await gcs.refreshPorts()
  if (!gcs.serialPorts.some((p) => p.name === serialPort.value)) {
    serialPort.value = gcs.serialPorts[0]?.name
  }
}

// Pick the usual baud for what the port looks like (radio vs. USB autopilot).
watch(serialPort, (name) => {
  const suggested = gcs.serialPorts.find((p) => p.name === name)?.suggested_baud
  const match = bauds.find((b) => Number(b) === suggested)
  if (match) baud.value = match
})

const validPort = (port: number | null): port is number =>
  port !== null && Number.isInteger(port) && port >= 1 && port <= 65535

const config = computed<LinkConfig | null>(() => {
  switch (linkType.value) {
    case 'serial':
      return serialPort.value && baud.value
        ? { kind: 'serial', port: serialPort.value, baud: Number(baud.value) }
        : null
    case 'udp':
      if (udpMode.value === 'listen') {
        return validPort(udpListenPort.value)
          ? { kind: 'udp_listen', bind_host: '0.0.0.0', port: udpListenPort.value }
          : null
      }
      return udpHost.value.trim() && validPort(udpRemotePort.value)
        ? { kind: 'udp_connect', host: udpHost.value.trim(), port: udpRemotePort.value }
        : null
    case 'tcp':
      return tcpHost.value.trim() && validPort(tcpPort.value)
        ? { kind: 'tcp', host: tcpHost.value.trim(), port: tcpPort.value }
        : null
    case 'sitl':
      if (sitlMode.value === 'start') return null
      if (sitlPreset.value === 'tcp-5760') return { kind: 'tcp', host: '127.0.0.1', port: 5760 }
      if (sitlPreset.value === 'udp-14550') return { kind: 'udp_listen', bind_host: '0.0.0.0', port: 14550 }
      return null
  }
  return null
})

const request = computed<LinkRequest | null>(() =>
  config.value
    ? { config: config.value, stream_profile: lowBandwidth.value ? 'low_bandwidth' : 'normal', name: null }
    : null,
)

const canSubmit = computed(() => (startsSitl.value ? !!sitlVehicle.value : !!request.value))

async function connect() {
  if (startsSitl.value) {
    if (!sitlVehicle.value) return
    busy.value = true
    await gcs.startSitl({ vehicle: sitlVehicle.value, wipe_params: sitlWipe.value })
    busy.value = false
    return
  }
  if (!request.value) return
  busy.value = true
  await gcs.openLink(request.value, linkType.value)
  busy.value = false
}

async function save() {
  if (!request.value) return
  await gcs.saveLink(linkConfigName(request.value.config), request.value)
}
</script>

<template>
  <form class="flex flex-col gap-3" @submit.prevent="connect">
    <SegmentedControl
      v-if="!props.type"
      v-model="linkType"
      :options="linkTypes"
      :label="t('connect.typeAriaLabel')"
      size="sm"
    />

    <!--
      Every link type is one line of fields plus one hint line. All panels
      share one grid cell and the inactive ones are hidden (invisible + inert:
      no focus, not in the accessibility tree), so the area keeps the size of
      the largest panel and switching type never resizes anything. The cell is
      as wide as the form (`grid-cols-1`): a plain grid grows with the longest
      hint, also a hidden one, and pushes the fields out of view.
    -->
    <div class="grid grid-cols-1" data-testid="link-fields">
      <div
        :class="panelClass('serial')"
        :inert="linkType !== 'serial' || undefined"
        data-testid="fields-serial"
      >
        <div class="grid grid-cols-[minmax(0,1fr)_auto_11rem] items-end gap-3">
          <SelectField
            v-model="serialPort"
            :label="t('connect.port')"
            :options="portOptions"
            :placeholder="gcs.loadingPorts ? t('connect.searchingPorts') : t('connect.noSerialPorts')"
          />
          <IconButton variant="secondary" :label="t('connect.refreshPorts')" @click="refreshPorts">
            <RefreshCw class="size-4" :class="{ 'animate-spin': gcs.loadingPorts }" aria-hidden="true" />
          </IconButton>
          <SelectField
            v-model="baud"
            :label="t('connect.baud')"
            :options="bauds.map((b) => ({ value: b, label: b }))"
          />
        </div>
        <p class="m-0 text-caption text-fg-muted">{{ t('connect.serialHint') }}</p>
      </div>

      <div :class="panelClass('udp')" :inert="linkType !== 'udp' || undefined" data-testid="fields-udp">
        <div class="grid grid-cols-[auto_9rem_minmax(0,1fr)] items-end gap-3">
          <div class="flex flex-col gap-1.5">
            <span class="text-label font-medium text-fg-muted">{{ t('connect.udpModeAriaLabel') }}</span>
            <SegmentedControl v-model="udpMode" :options="udpModes" :label="t('connect.udpModeAriaLabel')" />
          </div>
          <NumberField
            v-if="udpMode === 'listen'"
            v-model="udpListenPort"
            :label="t('connect.listenPortShort')"
            :min="1"
            :max="65535"
          />
          <NumberField v-else v-model="udpRemotePort" :label="t('connect.port')" :min="1" :max="65535" />
          <!-- Host only matters when connecting out; its cell stays so nothing moves. -->
          <TextField
            v-model="udpHost"
            :class="{ invisible: udpMode !== 'connect' }"
            :inert="udpMode !== 'connect' || undefined"
            :label="t('connect.host')"
            placeholder="192.168.144.10"
          />
        </div>
        <p class="m-0 text-caption text-fg-muted">
          {{ udpMode === 'listen' ? t('connect.udpListenHint') : t('connect.udpConnectHint') }}
        </p>
      </div>

      <div :class="panelClass('tcp')" :inert="linkType !== 'tcp' || undefined" data-testid="fields-tcp">
        <div class="grid grid-cols-[minmax(0,1fr)_9rem] items-end gap-3">
          <TextField v-model="tcpHost" :label="t('connect.host')" placeholder="127.0.0.1" />
          <NumberField v-model="tcpPort" :label="t('connect.port')" :min="1" :max="65535" />
        </div>
        <p class="m-0 text-caption text-fg-muted">{{ t('connect.tcpHint') }}</p>
      </div>

      <div :class="panelClass('sitl')" :inert="linkType !== 'sitl' || undefined" data-testid="fields-sitl">
        <div class="grid grid-cols-[auto_minmax(0,1fr)] items-end gap-3">
          <div class="flex flex-col gap-1.5">
            <span class="text-label font-medium text-fg-muted">{{ t('connect.sitlModeLabel') }}</span>
            <SegmentedControl v-model="sitlMode" :options="sitlModes" :label="t('connect.sitlModeLabel')" />
          </div>
          <!-- Both modes share one cell, so switching never moves anything. -->
          <div class="grid grid-cols-1">
            <SelectField
              v-model="sitlPreset"
              :class="['[grid-area:1/1]', { invisible: sitlMode !== 'running' }]"
              :inert="sitlMode !== 'running' || undefined"
              :label="t('connect.sitlPreset')"
              :options="sitlPresets"
            />
            <div
              :class="[
                'grid grid-cols-[minmax(0,1fr)_auto] items-end gap-3 [grid-area:1/1]',
                { invisible: sitlMode !== 'start' },
              ]"
              :inert="sitlMode !== 'start' || undefined"
              data-testid="sitl-start-fields"
            >
              <SelectField
                v-model="sitlVehicle"
                :label="t('connect.sitlVehicle')"
                :options="sitlVehicleOptions"
                :placeholder="t('connect.sitlNoBuild')"
              />
              <SwitchField v-model="sitlWipe" :label="t('connect.sitlDefaults')" />
            </div>
          </div>
        </div>
        <p class="m-0 truncate text-caption text-fg-muted" :title="sitlHint">{{ sitlHint }}</p>
      </div>
    </div>

    <div class="flex items-center gap-3">
      <SwitchField v-model="lowBandwidth" :label="t('connect.lowBandwidth')" />
      <AppButton v-if="!props.type" class="ml-auto" :disabled="!request" @click="save">{{
        t('connect.save')
      }}</AppButton>
      <AppButton
        type="submit"
        variant="primary"
        class="min-w-40"
        :class="{ 'ml-auto': props.type }"
        :disabled="!canSubmit"
        :loading="busy"
      >
        {{ startsSitl ? t('connect.startSitl') : (props.submitLabel ?? t('connect.connect')) }}
      </AppButton>
    </div>
  </form>
</template>
