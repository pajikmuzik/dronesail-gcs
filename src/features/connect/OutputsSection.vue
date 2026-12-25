<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowRightLeft, Trash2 } from '@lucide/vue'
import { AppButton, IconButton, NumberField, TextField } from '@/ui'
import { useGcsStore } from '@/stores/gcs'

/**
 * Opt-in forwarding of all vehicle traffic to another tool (QGC, MAVProxy, a
 * script). Off unless the user adds an output here; every active output is
 * listed, so nothing is shared silently.
 */
const { t } = useI18n()
const gcs = useGcsStore()

const host = ref('127.0.0.1')
const port = ref<number | null>(14551)

async function add() {
  if (!host.value.trim() || port.value === null) return
  await gcs.addOutput({ kind: 'udp_send', host: host.value.trim(), port: port.value })
}
</script>

<template>
  <section class="flex flex-col gap-2" data-testid="outputs-section">
    <h2 class="m-0 flex items-center gap-2 text-title-sm font-semibold">
      <ArrowRightLeft class="size-4" aria-hidden="true" />
      {{ t('connect.outputs.title') }}
    </h2>
    <p class="m-0 text-body-sm text-fg-muted">{{ t('connect.outputs.description') }}</p>

    <ul v-if="gcs.outputs.length" class="m-0 flex list-none flex-col gap-1 p-0">
      <li
        v-for="output in gcs.outputs"
        :key="output.id"
        class="flex items-center gap-2 rounded-sm bg-surface-2 py-1 pl-3 pr-1 text-body-sm"
      >
        <span class="flex-1 font-mono">{{
          t('connect.outputs.target', { host: output.config.host, port: output.config.port })
        }}</span>
        <span class="text-label text-fg-subtle">
          {{
            t('connect.outputs.counts', { sent: output.tx_frames ?? '—', received: output.rx_frames ?? '—' })
          }}
        </span>
        <span v-if="output.error" class="text-label text-bad">{{ output.error }}</span>
        <IconButton :label="t('connect.outputs.remove')" @click="gcs.removeOutput(output.id)">
          <Trash2 class="size-4" aria-hidden="true" />
        </IconButton>
      </li>
    </ul>

    <form class="grid grid-cols-[minmax(0,1fr)_9rem_auto] items-end gap-3" @submit.prevent="add">
      <TextField v-model="host" :label="t('connect.host')" placeholder="127.0.0.1" />
      <NumberField v-model="port" :label="t('connect.port')" :min="1" :max="65535" />
      <AppButton type="submit" class="min-w-40" :disabled="!host.trim() || port === null">
        {{ t('connect.outputs.add') }}
      </AppButton>
    </form>
  </section>
</template>
