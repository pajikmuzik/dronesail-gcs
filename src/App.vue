<script setup lang="ts">
import { RouterView, useRoute } from 'vue-router'
import { ToastHost } from '@/ui'
import { toastPlace } from '@/app/toastPlace'
import { useRestartNotice } from '@/app/useRestartNotice'
import { useUpdateNotice } from '@/app/useUpdateNotice'

const route = useRoute()
useRestartNotice()
useUpdateNotice()
</script>

<template>
  <RouterView />
  <ToastHost :style="toastPlace(route.meta.mode)" />
</template>
