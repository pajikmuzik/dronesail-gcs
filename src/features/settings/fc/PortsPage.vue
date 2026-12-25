<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useParamMetaStore } from '@/stores/paramMeta'
import { useParamsStore } from '@/stores/params'
import ParamField from '../shared/ParamField.vue'
import ParamsReady from '../shared/ParamsReady.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'

/**
 * Flight Controller › Ports: a card per serial port the vehicle has
 * (`SERIALn_PROTOCOL`, `_BAUD`, `_OPTIONS`). A MAVLink port also shows its
 * channel's `MAVn_OPTIONS`: ArduPilot numbers MAVLink channels in serial
 * port order, counting the ports set to MAVLink1 or MAVLink2 at boot
 * (`AP_SerialManager::find_serial(SerialProtocol_MAVLink, i)`), so the
 * numbering follows the vehicle's values, not a draft. Ports set to "None"
 * come after the ones in use. Changes take effect after a reboot.
 */
const { t } = useI18n()
const params = useParamsStore()
const metaStore = useParamMetaStore()

/** `SERIALn_PROTOCOL` codes (4.7.1 metadata). */
const PROTOCOL_NONE = -1
const MAVLINK_PROTOCOLS: ReadonlySet<number> = new Set([1, 2])
const MAX_PORTS = 10

interface Port {
  n: number
  protocol: number | null
  protocolLabel: string
  /** MAVLink channel number (1-based, as in `MAVn_`), for MAVLink ports. */
  channel: number | null
}

const ports = computed<Port[]>(() => {
  const values = new Map((params.current?.params ?? []).map((p) => [p.name, p.value]))
  let channel = 0
  const list: Port[] = []
  for (let n = 0; n < MAX_PORTS; n++) {
    const name = `SERIAL${n}_PROTOCOL`
    if (!values.has(name)) continue
    const protocol = values.get(name) ?? null
    const mavlink = protocol !== null && MAVLINK_PROTOCOLS.has(protocol)
    if (mavlink) channel += 1
    const label = metaStore.of(name)?.options.find((o) => o.value === protocol)?.label
    list.push({
      n,
      protocol,
      protocolLabel: label ?? (protocol === null ? '—' : String(protocol)),
      channel: mavlink ? channel : null,
    })
  }
  return list
})
/** Ports in use first, then the ones set to "None". */
const sorted = computed(() => {
  const unused = (p: Port) => p.protocol === PROTOCOL_NONE
  return [...ports.value.filter((p) => !unused(p)), ...ports.value.filter(unused)]
})

const title = (n: number) => (n === 0 ? t('fc.ports.usb') : t('fc.ports.serial', { n }))
</script>

<template>
  <ParamsReady>
    <div class="flex flex-col gap-5" data-testid="ports-page">
      <WarningNote :title="t('fc.ports.warnTitle')">{{ t('fc.ports.warn') }}</WarningNote>

      <p v-if="ports.length === 0" class="m-0 text-body-sm text-fg-muted">{{ t('fc.ports.none') }}</p>

      <div class="grid gap-5 2xl:grid-cols-2">
        <SettingsCard v-for="p in sorted" :key="p.n" :title="title(p.n)" :data-testid="`port-${p.n}`">
          <template #actions>
            <span class="rounded-pill bg-surface-2 px-3 py-1 text-caption font-medium text-fg-muted">
              {{ p.protocolLabel }}
            </span>
          </template>
          <div class="flex flex-col">
            <ParamField :name="`SERIAL${p.n}_PROTOCOL`" />
            <ParamField :name="`SERIAL${p.n}_BAUD`" />
            <ParamField :name="`SERIAL${p.n}_OPTIONS`" />
            <ParamField v-if="p.channel !== null" :name="`MAV${p.channel}_OPTIONS`" />
          </div>
          <p v-if="p.channel !== null" class="m-0 text-caption text-fg-muted">
            {{ t('fc.ports.channel', { n: p.channel }) }}
          </p>
        </SettingsCard>
      </div>
    </div>
  </ParamsReady>
</template>
