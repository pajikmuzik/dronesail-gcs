<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { SelectField, SwitchField } from '@/ui'
import RcChannelsCard from '../fc/RcChannelsCard.vue'
import { useSetupVehicle } from '../setup/useSetupVehicle'
import ParamField from '../shared/ParamField.vue'
import SettingsCard from '../shared/SettingsCard.vue'
import WarningNote from '../shared/WarningNote.vue'
import ReviewAndWrite from './ReviewAndWrite.vue'
import SetupStep from './SetupStep.vue'
import {
  RECEIVERS,
  mayBeOwnLink,
  pickablePorts,
  rcInputPorts,
  receiverValues,
  type Receiver,
} from './receivers'

/** Step 3: the receiver's type and port, then the live channels and their calibration. */
const { t } = useI18n()
const { param, vehicle } = useSetupVehicle()

const receiver = ref<Receiver | undefined>()
const port = ref<string | undefined>()
const elrs420k = ref(false)
watch(
  () => vehicle.value?.system_id,
  () => {
    receiver.value = undefined
    port.value = undefined
    elrs420k.value = false
  },
)
const receivers = computed(() =>
  RECEIVERS.map((value) => ({ value, label: t(`firstSetup.receiver.type.${value}`) })),
)
const ports = computed(() =>
  pickablePorts(param).map((n) => ({ value: String(n), label: t('fc.ports.serial', { n }) })),
)
const needsPort = computed(() => receiver.value !== undefined && receiver.value !== 'pin')
const wanted = computed(() =>
  receiver.value && needsPort.value && port.value
    ? receiverValues(receiver.value, Number(port.value), elrs420k.value, param)
    : null,
)
const ownLink = computed(
  () => needsPort.value && port.value !== undefined && mayBeOwnLink(param, Number(port.value)),
)
const nowOn = computed(() => rcInputPorts(param).join(', '))

const channel = ref(1)
</script>

<template>
  <SetupStep step="receiver">
    <SettingsCard :title="t('firstSetup.receiver.title')" :description="t('firstSetup.receiver.description')">
      <ReviewAndWrite :wanted="wanted" testid="receiver">
        <div class="grid items-start gap-x-5 gap-y-4 md:grid-cols-2">
          <SelectField
            v-model="receiver"
            :label="t('firstSetup.receiver.pick')"
            :options="receivers"
            :placeholder="t('firstSetup.choose')"
            data-testid="receiver-type"
          />
          <SelectField
            v-if="receiver !== 'pin'"
            v-model="port"
            :label="t('firstSetup.receiver.port')"
            :options="ports"
            :placeholder="t('firstSetup.choose')"
            :hint="
              nowOn ? t('firstSetup.receiver.nowOn', { ports: nowOn }) : t('firstSetup.receiver.portHint')
            "
            data-testid="receiver-port"
          />
        </div>
        <p v-if="receiver" class="m-0 text-body-sm text-fg-muted" data-testid="receiver-hint">
          {{ t(`firstSetup.receiver.hint.${receiver}`) }}
        </p>
        <SwitchField
          v-if="receiver === 'crsf'"
          v-model="elrs420k"
          :label="t('firstSetup.receiver.elrs420k')"
          :description="t('firstSetup.receiver.elrs420kHint')"
        />
        <WarningNote
          v-if="ownLink"
          :title="t('firstSetup.receiver.ownLinkTitle')"
          data-testid="receiver-own-link"
        >
          {{ t('firstSetup.receiver.ownLink') }}
        </WarningNote>
      </ReviewAndWrite>
    </SettingsCard>
    <RcChannelsCard v-model:selected="channel" />
    <SettingsCard
      :title="t('setup.radio.channel', { n: channel })"
      :description="t('firstSetup.receiver.reverse')"
    >
      <ParamField :name="`RC${channel}_REVERSED`" />
    </SettingsCard>
  </SetupStep>
</template>
