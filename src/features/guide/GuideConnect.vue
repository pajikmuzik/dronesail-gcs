<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Cpu, RadioTower, Usb, Wifi } from '@lucide/vue'
import { SegmentedControl } from '@/ui'
import { useGcsStore } from '@/stores/gcs'
import ConnectForm from '@/features/connect/ConnectForm.vue'
import LinkCard from '@/features/connect/LinkCard.vue'

/** Step 1: what the vehicle is connected with, and only the fields for that. */
const { t } = useI18n()
const gcs = useGcsStore()

type Way = 'usb' | 'radio' | 'network' | 'simulator'
const way = ref<Way>('usb')
const ways = computed(() => [
  { value: 'usb' as const, label: t('guide.connect.usb'), icon: Usb },
  { value: 'radio' as const, label: t('guide.connect.radio'), icon: RadioTower },
  { value: 'network' as const, label: t('guide.connect.network'), icon: Wifi },
  { value: 'simulator' as const, label: t('guide.connect.simulator'), icon: Cpu },
])
const LINK_TYPE = { usb: 'serial', radio: 'serial', network: 'udp', simulator: 'sitl' } as const

const hint = computed(() => {
  if (way.value !== 'simulator') return t(`guide.connect.${way.value}Hint`)
  return gcs.sitl.available.length ? t('guide.connect.simulatorHint') : t('guide.connect.simulatorMissing')
})
const heard = computed(() => gcs.activeVehicle !== null && !gcs.activeVehicle.stale)
</script>

<template>
  <div class="flex flex-col gap-4">
    <template v-if="gcs.links.length">
      <p class="m-0 text-body-sm" role="status">
        {{ heard ? t('guide.connect.connected') : t('guide.connect.waiting') }}
      </p>
      <LinkCard
        v-for="link in gcs.links"
        :key="link.id"
        :link="link"
        :vehicles="gcs.vehicles"
        @disconnect="gcs.closeLink"
      />
    </template>
    <template v-else>
      <SegmentedControl v-model="way" :options="ways" :label="t('guide.connect.wayLabel')" />
      <!-- Room for the longest one. -->
      <p class="m-0 min-h-24 text-body-sm" data-testid="guide-hint">{{ hint }}</p>
      <ConnectForm :type="LINK_TYPE[way]" />
    </template>
  </div>
</template>
