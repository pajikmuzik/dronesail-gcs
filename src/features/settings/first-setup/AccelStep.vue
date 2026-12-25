<script setup lang="ts">
import AccelCalibrationCard from '../sensors/AccelCalibrationCard.vue'
import CalibrationLeaveGuard from '../sensors/CalibrationLeaveGuard.vue'
import LevelCard from '../sensors/LevelCard.vue'
import { useCalibration } from '../sensors/useCalibration'
import SetupStep from './SetupStep.vue'

/** Step 2: the accelerometer's six poses, then level. */
const { accelRunning } = useCalibration()
</script>

<template>
  <SetupStep step="accel">
    <div class="grid gap-5 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
      <AccelCalibrationCard />
      <LevelCard />
    </div>
  </SetupStep>
  <CalibrationLeaveGuard :of="accelRunning ? 'accel' : null" />
</template>
