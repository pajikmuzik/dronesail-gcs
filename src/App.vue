<script setup lang="ts">
import { RouterView } from 'vue-router'
import { ToastHost } from '@/ui'
import { useRestartNotice } from '@/app/useRestartNotice'

useRestartNotice()
</script>

<template>
  <RouterView />
  <ToastHost />
</template>
