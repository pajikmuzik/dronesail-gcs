<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, AppDialog, StateView, TextField } from '@/ui'
import { version } from '../../../../package.json'
import SettingsCard from '../shared/SettingsCard.vue'
import UpdateCard from './UpdateCard.vue'
import { loadLicence, loadThirdParty, type ThirdPartyPackage } from './thirdParty'

/**
 * Preferences › About: version, updates, the app's licence (GPL-3.0-or-later, ADR 0030),
 * and the packages and data of others with their licences.
 */
const { t } = useI18n()

/** Not translated: an address. */
const SOURCE = 'github.com/pajikmuzik/dronesail-gcs'

const packages = ref<ThirdPartyPackage[]>([])
const state = ref<'loading' | 'ready' | 'failed'>('loading')
onMounted(async () => {
  try {
    packages.value = await loadThirdParty()
    state.value = 'ready'
  } catch {
    state.value = 'failed'
  }
})

const search = ref('')
const shown = computed(() => {
  const words = search.value.trim().toLowerCase()
  return packages.value.filter((p) => `${p.name} ${p.licence}`.toLowerCase().includes(words))
})

// One dialog for all texts.
const open = ref(false)
const text = ref({ title: '', body: '' })
function show(title: string, body: string) {
  text.value = { title, body }
  open.value = true
}
async function showLicence() {
  show(t('preferences.about.licenceTitle'), await loadLicence())
}
</script>

<template>
  <div class="grid items-start gap-5 xl:grid-cols-2">
    <div class="flex min-w-0 flex-col gap-5">
      <SettingsCard
        :title="t('preferences.about.name')"
        :description="t('preferences.about.version', { version })"
      >
        <p class="m-0 text-body-sm">{{ t('preferences.about.copyright') }}</p>
        <p class="m-0 text-body-sm">{{ t('preferences.about.licence') }}</p>
        <p class="m-0 text-body-sm">
          <span class="text-fg-muted">{{ t('preferences.about.source') }}</span>
          <span class="ml-2 break-all select-text">{{ SOURCE }}</span>
        </p>
        <AppButton class="self-start" data-testid="read-licence" @click="showLicence">{{
          t('preferences.about.readLicence')
        }}</AppButton>
      </SettingsCard>

      <UpdateCard />

      <SettingsCard :title="t('preferences.about.thanks.title')">
        <p class="m-0 text-body-sm">{{ t('preferences.about.thanks.centre') }}</p>
      </SettingsCard>

      <SettingsCard :title="t('preferences.about.data.title')">
        <dl class="m-0 flex flex-col gap-3 text-body-sm">
          <div>
            <dt class="text-fg-muted">{{ t('preferences.about.data.params') }}</dt>
            <dd class="m-0">{{ t('preferences.about.data.paramsBy') }}</dd>
          </div>
          <div>
            <dt class="text-fg-muted">{{ t('preferences.about.data.map') }}</dt>
            <dd class="m-0">{{ t('preferences.about.data.mapBy') }}</dd>
          </div>
        </dl>
        <p class="m-0 text-caption text-fg-muted">{{ t('preferences.about.data.maps') }}</p>
      </SettingsCard>
    </div>

    <SettingsCard
      :title="t('preferences.about.packages.title')"
      :description="t('preferences.about.packages.hint')"
    >
      <StateView v-if="state === 'failed'" kind="error" :title="t('preferences.about.packages.failed')" />
      <template v-else>
        <TextField v-model="search" :label="t('preferences.about.packages.search')" />
        <p class="m-0 text-caption text-fg-muted tabular-nums" role="status">
          {{ t('preferences.about.packages.count', { shown: shown.length, total: packages.length }) }}
        </p>
        <!-- A fixed height: the card stays put while the list is searched. -->
        <div class="scroll-y h-96 rounded-sm border border-line">
          <p v-if="state === 'ready' && !shown.length" class="m-0 p-3 text-body-sm text-fg-muted">
            {{ t('preferences.about.packages.none') }}
          </p>
          <ul class="m-0 list-none p-0">
            <li v-for="(item, index) in shown" :key="index" class="border-b border-line last:border-b-0">
              <button
                type="button"
                class="flex min-h-hit w-full items-center justify-between gap-4 px-3 text-left text-body-sm hover:bg-surface-2"
                data-testid="third-party"
                @click="show(`${item.name} ${item.version}`, item.text)"
              >
                <span class="min-w-0 truncate">{{ `${item.name} ${item.version}` }}</span>
                <span class="shrink-0 text-caption text-fg-muted">{{ item.licence }}</span>
              </button>
            </li>
          </ul>
        </div>
      </template>
    </SettingsCard>

    <AppDialog v-model:open="open" :title="text.title" width="lg">
      <pre
        class="m-0 font-mono text-caption break-words whitespace-pre-wrap select-text"
        data-testid="licence-text"
        >{{ text.body }}</pre>
    </AppDialog>
  </div>
</template>
