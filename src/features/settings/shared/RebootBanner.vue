<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { RotateCcw } from '@lucide/vue'
import { AppButton, ConfirmDialog } from '@/ui'
import { useVehicleDialog } from '@/composables/useVehicleDialog'
import { useVehicleReboot } from './useVehicleReboot'

/**
 * "Reboot needed" notice for a Settings tab: sits in the page's title row,
 * so it never pushes the content down when it appears. Names the waiting
 * parameters (all of them in the confirm dialog) and offers the reboot,
 * which is allowed only while disarmed; the reason is shown, not hovered.
 * The live region is always mounted so screen readers announce the notice.
 */
const { t } = useI18n()
const { canReboot, pending, dialogDescription, reboot } = useVehicleReboot()
const dialog = useVehicleDialog()
</script>

<template>
  <div role="status" class="flex min-w-0 justify-end">
    <div
      v-if="pending.length > 0"
      class="flex h-hit min-w-0 items-center gap-3 overflow-hidden rounded-md bg-warn-soft pl-3"
      data-testid="reboot-banner"
    >
      <RotateCcw class="size-4 shrink-0 text-warn" aria-hidden="true" />
      <p class="m-0 flex min-w-0 flex-col text-body-sm leading-tight">
        <span class="truncate font-semibold">{{
          t('settings.reboot.title', { count: pending.length })
        }}</span>
        <span class="truncate text-caption text-fg-muted" :title="pending.join(', ')">
          {{ canReboot ? pending.join(', ') : t('params.reboot.disarmedOnly') }}
        </span>
      </p>
      <AppButton :disabled="!canReboot" data-testid="reboot-banner-button" @click="dialog = true">
        {{ t('flight.action.reboot') }}
      </AppButton>
      <ConfirmDialog
        v-model:open="dialog"
        :title="t('flight.rebootDialog.title')"
        :description="dialogDescription"
        :confirm-label="t('flight.action.reboot')"
        @confirm="reboot()"
      />
    </div>
  </div>
</template>
