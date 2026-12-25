<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { StateView } from '@/ui'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import { decodeDeviceId, type SensorClass } from '../shared/decodeDeviceId'
import SettingsCard from '../shared/SettingsCard.vue'
import { busText } from './sensorView'

/**
 * Sensors › HW ID: the sensor chips the autopilot found, decoded from its
 * device ID parameters and grouped by sensor class. Read-only; a slot whose
 * ID is 0 (nothing there) is left out.
 */
const { t } = useI18n()
const { vehicle, param, paramsLoaded, params } = useSetupVehicle({ withParams: true })

const GROUPS: readonly { key: string; kind: SensorClass; names: readonly string[] }[] = [
  { key: 'accel', kind: 'imu', names: ['INS_ACC_ID', 'INS_ACC2_ID', 'INS_ACC3_ID'] },
  { key: 'gyro', kind: 'imu', names: ['INS_GYR_ID', 'INS_GYR2_ID', 'INS_GYR3_ID'] },
  {
    key: 'compass',
    kind: 'compass',
    names: [1, 2, 3, 4, 5, 6, 7, 8].map((n) => (n === 1 ? 'COMPASS_DEV_ID' : `COMPASS_DEV_ID${n}`)),
  },
  { key: 'baro', kind: 'baro', names: ['BARO1_DEVID', 'BARO2_DEVID', 'BARO3_DEVID'] },
  {
    key: 'airspeed',
    kind: 'airspeed',
    names: [1, 2, 3, 4, 5, 6].map((n) => (n === 1 ? 'ARSPD_DEVID' : `ARSPD${n}_DEVID`)),
  },
]

const groups = computed(() =>
  GROUPS.map((g) => ({
    ...g,
    rows: g.names.flatMap((name) => {
      const id = decodeDeviceId(param(name), g.kind)
      if (!id) return []
      return [
        {
          name,
          device:
            id.device ??
            (id.busType === 'dronecan'
              ? t('sensors.device.dronecanDevice')
              : t('sensors.device.unknownType', { type: id.devtype })),
          bus: busText(id, t),
          raw: `${id.raw} (0x${id.raw.toString(16).toUpperCase().padStart(6, '0')})`,
        },
      ]
    }),
  })).filter((g) => g.rows.length > 0),
)
</script>

<template>
  <div class="flex flex-col gap-5" data-testid="hwid-page">
    <SettingsCard v-if="!vehicle">
      <StateView :title="t('setup.noVehicleTitle')" :description="t('sensors.noVehicle')" />
    </SettingsCard>
    <SettingsCard v-else-if="!paramsLoaded">
      <StateView
        :title="t('sensors.hwid.needParams')"
        :description="params.busy ? t('sensors.hwid.downloading') : t('sensors.hwid.needParamsHint')"
      />
    </SettingsCard>
    <SettingsCard v-else-if="groups.length === 0">
      <StateView :title="t('sensors.hwid.none')" :description="t('sensors.hwid.noneHint')" />
    </SettingsCard>
    <template v-else>
      <SettingsCard
        v-for="g in groups"
        :key="g.key"
        :title="t('sensors.hwid.group', { name: t(`sensors.hwid.groups.${g.key}`), count: g.rows.length })"
        :data-testid="`hwid-group-${g.key}`"
      >
        <div class="overflow-x-auto">
          <table class="w-full table-fixed border-collapse text-body-sm">
            <thead class="text-left text-caption text-fg-muted">
              <tr class="border-b border-line">
                <th class="w-44 py-2 pr-4 font-medium">{{ t('sensors.hwid.col.param') }}</th>
                <th class="w-40 py-2 pr-4 font-medium">{{ t('sensors.hwid.col.device') }}</th>
                <th class="py-2 pr-4 font-medium">{{ t('sensors.hwid.col.bus') }}</th>
                <th class="w-44 py-2 text-right font-medium">{{ t('sensors.hwid.col.raw') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="row in g.rows"
                :key="row.name"
                class="h-hit border-b border-line last:border-0"
                :data-testid="`hwid-${row.name}`"
              >
                <td class="truncate pr-4 font-mono text-caption">{{ row.name }}</td>
                <td class="truncate pr-4 font-medium">{{ row.device }}</td>
                <td class="py-1 pr-4 break-words text-fg-muted">{{ row.bus }}</td>
                <td class="truncate text-right text-fg-muted tabular-nums">{{ row.raw }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </SettingsCard>
    </template>
  </div>
</template>
