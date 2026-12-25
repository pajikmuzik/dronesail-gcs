import { defineStore } from 'pinia'
import { ref } from 'vue'

export type MainMode = 'live' | 'plan'

/** Shell-level UI state that several components share. */
export const useUiStore = defineStore('ui', () => {
  /** The view Settings returns to. */
  const lastMainMode = ref<MainMode>('live')
  const connectOpen = ref(false)
  /** The first-run guide, opened by itself once or from Preferences. */
  const guideOpen = ref(false)
  /** The safety notice, opened by itself until it is accepted, or from Preferences. */
  const safetyOpen = ref(false)

  return { lastMainMode, connectOpen, guideOpen, safetyOpen }
})
