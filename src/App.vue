<script setup lang="ts">
import { RouterView } from 'vue-router'
import { ToastHost } from '@/ui'
import { useRestartNotice } from '@/app/useRestartNotice'
import { useUpdateNotice } from '@/app/useUpdateNotice'

useRestartNotice()
useUpdateNotice()
</script>

<template>
  <RouterView />
  <ToastHost />
</template>
