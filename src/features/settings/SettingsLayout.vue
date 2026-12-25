<script setup lang="ts">
import { computed, ref, watchEffect } from 'vue'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ArrowLeft, Bug } from '@lucide/vue'
import { useUiStore } from '@/stores/ui'
import { DEFAULT_CATEGORY, SETTINGS_CATEGORIES, findCategory, findTab, legacyRoute } from './categories'
import ConnectionPage from './ConnectionPage.vue'
import PlaceholderPage from './PlaceholderPage.vue'
import ReportBugDialog from './ReportBugDialog.vue'
import TabbedCategoryPage from './TabbedCategoryPage.vue'
import FirmwarePage from './firmware/FirmwarePage.vue'
import ParametersPage from './parameters/ParametersPage.vue'

/**
 * Configurator-style Settings: category sidebar on the left, page on the
 * right, a clear way back to Live/Plan (button, Esc or ","). Flight
 * Controller and Sensors carry their tabs on the page (ADR 0008).
 */
const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const ui = useUiStore()

const categoryId = computed(() => String(route.params.category ?? DEFAULT_CATEGORY))
const tabId = computed(() => (route.params.tab ? String(route.params.tab) : undefined))
const category = computed(() => findCategory(categoryId.value))
const tab = computed(() => findTab(category.value, tabId.value))

// An old URL → its new place; unknown category → the default one. A tabbed
// category without a (known) tab → its first tab; a single page ignores a
// stray tab in the URL. Every target matches none of these branches.
watchEffect(() => {
  const cat = category.value
  if (!cat) {
    const legacy = legacyRoute(categoryId.value, tabId.value)
    void router.replace({ name: 'settings', params: legacy ?? { category: DEFAULT_CATEGORY } })
  } else if (cat.tabs && !tab.value) {
    const first = cat.tabs[0]
    if (first) void router.replace({ name: 'settings', params: { category: cat.id, tab: first.id } })
  } else if (!cat.tabs && tabId.value) {
    void router.replace({ name: 'settings', params: { category: cat.id } })
  }
})

const reportOpen = ref(false)

const backLabel = computed(() =>
  ui.lastMainMode === 'plan' ? t('settings.backToPlan') : t('settings.backToLive'),
)
</script>

<template>
  <div class="grid h-full grid-cols-[13rem_minmax(0,1fr)] xl:grid-cols-[17rem_minmax(0,1fr)]">
    <nav
      class="flex min-h-0 flex-col scroll-y gap-4 border-r border-line bg-surface p-3 pr-0.5"
      :aria-label="t('settings.navAriaLabel')"
    >
      <button
        type="button"
        class="inline-flex min-h-hit items-center gap-2 rounded-sm px-3 text-body-sm font-medium text-fg-muted hover:bg-surface-2 hover:text-fg"
        aria-keyshortcuts="Escape"
        @click="emit('close')"
      >
        <ArrowLeft class="size-4" aria-hidden="true" />
        {{ backLabel }}
      </button>
      <h1 class="m-0 px-3 text-title-sm font-semibold">{{ t('settings.title') }}</h1>
      <ul class="m-0 flex list-none flex-col gap-0.5 p-0">
        <li v-for="cat in SETTINGS_CATEGORIES" :key="cat.id">
          <!-- A category with sub-pages is highlighted through its open sub-page. -->
          <RouterLink
            :to="{ name: 'settings', params: { category: cat.id } }"
            class="flex min-h-hit items-center gap-3 rounded-sm px-3 text-body-sm font-medium no-underline text-fg-muted hover:bg-surface-2 hover:text-fg"
            :class="
              cat.id !== categoryId
                ? ''
                : cat.tabs
                  ? 'text-fg'
                  : 'bg-accent-soft text-accent hover:bg-accent-soft hover:text-accent'
            "
            :aria-current="cat.id === categoryId && !cat.tabs ? 'page' : undefined"
            :data-testid="`settings-nav-${cat.id}`"
          >
            <component :is="cat.icon" class="size-[18px] shrink-0" aria-hidden="true" />
            {{ t(`${cat.key}.title`) }}
          </RouterLink>
          <ul
            v-if="cat.tabs && cat.id === categoryId"
            class="m-0 mt-0.5 flex list-none flex-col gap-0.5 p-0 pl-9"
          >
            <li v-for="sub in cat.tabs" :key="sub.id">
              <RouterLink
                :to="{ name: 'settings', params: { category: cat.id, tab: sub.id } }"
                class="flex min-h-hit items-center rounded-sm px-3 text-body-sm no-underline text-fg-muted hover:bg-surface-2 hover:text-fg"
                :class="
                  sub.id === tabId
                    ? 'bg-accent-soft font-medium text-accent hover:bg-accent-soft hover:text-accent'
                    : ''
                "
                :aria-current="sub.id === tabId ? 'page' : undefined"
                :data-testid="`settings-nav-${cat.id}-${sub.id}`"
              >
                {{ t(`${sub.key}.title`) }}
              </RouterLink>
            </li>
          </ul>
        </li>
      </ul>
      <button
        type="button"
        class="mt-auto inline-flex min-h-hit shrink-0 items-center gap-3 rounded-sm px-3 text-left text-body-sm font-medium text-fg-muted hover:bg-surface-2 hover:text-fg"
        data-testid="report-bug-open"
        @click="reportOpen = true"
      >
        <Bug class="size-[18px] shrink-0" aria-hidden="true" />
        {{ t('report.open') }}
      </button>
    </nav>
    <ReportBugDialog v-model:open="reportOpen" />
    <!-- The parameter table scrolls itself, so its page fills the whole area. -->
    <div v-if="categoryId === 'parameters'" class="min-h-0 px-4 pt-3 pb-1">
      <ParametersPage />
    </div>
    <!-- Tabbed pages are wide (tables next to live views); single pages stay narrow.
         Keyed by page, so every page opens scrolled to the top. -->
    <div v-else-if="category?.tabs" :key="`${categoryId}/${tabId}`" class="scroll-y min-h-0">
      <div class="mx-auto max-w-[110rem] px-6 py-6 xl:px-8">
        <TabbedCategoryPage v-if="tab" :key="`${category.id}/${tab.id}`" :category="category" :tab="tab" />
      </div>
    </div>
    <div v-else :key="categoryId" class="scroll-y min-h-0">
      <div class="mx-auto max-w-4xl px-10 py-8">
        <ConnectionPage v-if="categoryId === 'connection'" />
        <FirmwarePage v-else-if="categoryId === 'firmware'" />
        <PlaceholderPage
          v-else-if="category"
          :key="categoryId"
          :title="t(`${category.key}.title`)"
          :description="t(`${category.key}.description`)"
          :milestone="category.milestone"
        />
      </div>
    </div>
  </div>
</template>
