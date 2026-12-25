<script setup lang="ts">
import FlightModesCard from '../fc/FlightModesCard.vue'
import SetupStep from './SetupStep.vue'
import SwitchesCard from './SwitchesCard.vue'

/** Step 4: the flight-mode switch, the arm switch and the motor emergency stop. */
</script>

<template>
  <SetupStep step="modes">
    <FlightModesCard />
    <SwitchesCard />
  </SetupStep>
</template>
