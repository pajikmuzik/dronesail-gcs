<script setup lang="ts">
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { AppButton, AppDialog, TextField } from '@/ui'
import { useToastStore } from '@/ui/toasts'
import { nameProblem } from './filePaths'

/**
 * Asks for the name of a new folder or a new name for a file. The dialog
 * stays open until the vehicle has done it, and shows why it could not.
 */
const props = defineProps<{
  title: string
  description?: string
  confirmLabel: string
  /** The name shown at first. */
  initial: string
  /** Lower-case names already used in the folder. */
  taken: ReadonlySet<string>
  /** Resolves to the problem, or `null` when it is done. */
  submit: (name: string) => Promise<string | null>
}>()
const open = defineModel<boolean>('open', { required: true })
const { t } = useI18n()

const name = ref('')
const running = ref(false)
/** Nothing is called wrong before the pilot has typed or tried. */
const touched = ref(false)
const failure = ref<string | null>(null)
const form = useTemplateRef<HTMLFormElement>('form')

watch(open, async (now) => {
  if (!now) return
  name.value = props.initial
  touched.value = false
  failure.value = null
  await nextTick()
  // After the dialog has put the focus on its first control.
  setTimeout(() => {
    const input = form.value?.querySelector('input')
    const dot = props.initial.lastIndexOf('.')
    input?.focus()
    input?.setSelectionRange(0, dot > 0 ? dot : props.initial.length)
  })
})
watch(name, (now) => {
  if (now !== props.initial) touched.value = true
  failure.value = null
})

const typedProblem = computed(() => {
  const now = name.value
  // Another case of its own name is not taken by anyone else.
  const own = now.toLowerCase() === props.initial.toLowerCase()
  return nameProblem(now) ?? (!own && props.taken.has(now.toLowerCase()) ? t('files.name.taken') : null)
})
const shownProblem = computed(() => failure.value ?? (touched.value ? typedProblem.value : null) ?? undefined)

async function confirm() {
  touched.value = true
  if (typedProblem.value || running.value) return
  if (name.value === props.initial) {
    open.value = false
    return
  }
  running.value = true
  const title = props.title
  const problem = await props.submit(name.value)
  running.value = false
  if (problem === null) open.value = false
  else if (open.value) failure.value = problem
  // Closed meanwhile, by the pilot or because another vehicle is shown.
  else
    useToastStore().push({
      tone: 'bad',
      title: t('files.toast.notDone', { what: title }),
      description: problem,
    })
}
</script>

<template>
  <AppDialog v-model:open="open" :title="title" :description="description" width="sm">
    <form ref="form" data-testid="file-name-form" @submit.prevent="confirm">
      <TextField v-model="name" :label="t('files.dialog.nameLabel')" :error="shownProblem" />
    </form>
    <template #footer>
      <AppButton variant="ghost" @click="open = false">{{ t('common.cancel') }}</AppButton>
      <AppButton variant="primary" :loading="running" data-testid="file-name-confirm" @click="confirm">
        {{ confirmLabel }}
      </AppButton>
    </template>
  </AppDialog>
</template>
