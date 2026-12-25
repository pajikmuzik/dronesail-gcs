<script setup lang="ts">
import { computed, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton } from '@/ui'
import { useFilesStore } from '@/stores/files'
import { useFlightStore } from '@/stores/flight'
import { useParamsStore } from '@/stores/params'
import WarningNote from '../shared/WarningNote.vue'

/**
 * After a change in the scripts folder: ArduPilot loads scripts only when it
 * starts or is told to restart them. It says yes to that even with scripting
 * off, so the parameter is looked up.
 */
const { t } = useI18n()
const files = useFilesStore()
const params = useParamsStore()
const flight = useFlightStore()

const armed = computed(() => files.vehicle?.armed ?? false)
/** `undefined` until the parameters are read, `null` if there is no such parameter. */
const enabled = computed(() => {
  const list = params.current?.params
  return list && (list.find((p) => p.name === 'SCR_ENABLE')?.value ?? null)
})
watch(
  [
    () => files.scriptsChanged,
    armed,
    () => files.vehicle?.system_id,
    () => files.vehicle?.stale,
    () => params.busy,
    () => params.outdated,
  ],
  () => {
    if (files.scriptsChanged && !armed.value && enabled.value === undefined) params.ensureLoaded()
  },
  { immediate: true },
)
/** Reading the parameters failed, so it is not known whether scripting is on. */
const unknown = computed(() => enabled.value === undefined && params.lastError !== null)
</script>

<template>
  <div v-if="files.scriptsChanged" data-testid="scripts-note">
    <WarningNote v-if="enabled === 0" :title="t('files.scripts.offTitle')">
      {{ t('files.scripts.off') }}
    </WarningNote>
    <WarningNote v-else-if="enabled === null" :title="t('files.scripts.offTitle')">
      {{ t('files.scripts.none') }}
    </WarningNote>
    <WarningNote v-else :title="t('files.scripts.title')">
      <span class="flex flex-wrap items-center justify-between gap-3">
        {{
          armed
            ? t('files.scripts.textArmed')
            : unknown
              ? t('files.scripts.textUnknown')
              : t('files.scripts.text')
        }}
        <AppButton
          :disabled="
            armed || files.busy || (files.vehicle?.stale ?? true) || (enabled === undefined && !unknown)
          "
          :loading="flight.pending.has('restart_scripts')"
          data-testid="scripts-restart"
          @click="files.restartScripts()"
        >
          {{ t('files.scripts.restart') }}
        </AppButton>
      </span>
    </WarningNote>
  </div>
</template>
