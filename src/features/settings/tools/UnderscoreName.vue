<script setup lang="ts">
import { computed } from 'vue'

/** A MAVLink name that may wrap after an underscore instead of inside a word. */
const props = defineProps<{ name: string }>()
const parts = computed(() => props.name.split(/(?<=_)/))
</script>

<template>
  <span
    ><template v-for="(part, i) in parts" :key="i"><wbr v-if="i > 0" />{{ part }}</template></span
  >
</template>
