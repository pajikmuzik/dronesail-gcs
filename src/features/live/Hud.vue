<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useGcsStore } from '@/stores/gcs'
import { useUnits } from '@/composables/useUnits'
import { attitudeFeed } from './attitudeFeed'
import {
  RAD_TO_DEG,
  horizonTransform,
  rollPointerTransform,
  tapeTicks,
  wrap360,
  type AttitudeAngles,
} from './hudMath'
import { useAttitudeFrames } from './useAttitudeFrames'

/**
 * Primary flight display. The horizon, roll pointer and heading tape move in
 * animation frames from the interpolated attitude stream; speed and
 * altitude tapes follow the 4 Hz telemetry snapshot.
 */
const { t } = useI18n()
const gcs = useGcsStore()
const units = useUnits()

/** Attitude older than this is shown as stale. */
const ATTITUDE_STALE_MS = 1000
/** Geometry in SVG units (viewBox 320 × 220, centred). */
const PX_PER_DEG = 3.2
const HEADING_PX_PER_DEG = 2.2
const ROLL_RADIUS = 92
const ROLL_TICKS = [-60, -45, -30, -20, -10, 0, 10, 20, 30, 45, 60]
const LADDER = Array.from({ length: 35 }, (_, i) => (i - 17) * 5).filter((d) => d !== 0)
const HEADING = Array.from({ length: 145 }, (_, i) => i * 5 - 360)
const CARDINAL: Record<number, string> = { 0: 'N', 90: 'E', 180: 'S', 270: 'W' }

const horizon = ref<SVGGElement | null>(null)
const pointer = ref<SVGGElement | null>(null)
const heading = ref<SVGGElement | null>(null)
const headingText = ref<SVGTextElement | null>(null)
const hasAttitude = ref(false)
const stale = ref(false)

function draw(a: AttitudeAngles | null) {
  hasAttitude.value = a !== null
  if (a) {
    horizon.value?.setAttribute('transform', horizonTransform(a.roll, a.pitch, PX_PER_DEG))
    pointer.value?.setAttribute('transform', rollPointerTransform(a.roll))
    const hdg = wrap360(a.yaw * RAD_TO_DEG)
    heading.value?.setAttribute('transform', `translate(${(-hdg * HEADING_PX_PER_DEG).toFixed(2)} 0)`)
    if (headingText.value) headingText.value.textContent = String(Math.round(hdg) % 360).padStart(3, '0')
  }
}
useAttitudeFrames(draw)

// Nothing is drawn once the samples stop, so a timer tells when they are old.
let staleTimer: ReturnType<typeof setTimeout> | undefined
function watchAge() {
  clearTimeout(staleTimer)
  const lastAt = attitudeFeed.lastAt
  const left = lastAt === null ? 0 : lastAt + ATTITUDE_STALE_MS - performance.now()
  stale.value = left <= 0
  if (left > 0) staleTimer = setTimeout(() => (stale.value = true), left)
}
const stopWatchingAge = attitudeFeed.onChange(watchAge)
watchAge()
onBeforeUnmount(() => {
  stopWatchingAge()
  clearTimeout(staleTimer)
})

const vehicle = computed(() => gcs.activeVehicle)
const telemetry = computed(() => vehicle.value?.telemetry ?? null)
const usesAirspeed = computed(() => vehicle.value?.class === 'plane' || vehicle.value?.class === 'quad_plane')

const speedMps = computed(() => {
  const vfr = telemetry.value?.vfr
  if (!vfr) return null
  return usesAirspeed.value ? vfr.airspeed_mps : vfr.groundspeed_mps
})
const altM = computed(() => telemetry.value?.position?.alt_rel_m ?? null)
const climbMps = computed(() => telemetry.value?.vfr?.climb_mps ?? null)

const speed = computed(() => units.speed(speedMps.value))
const alt = computed(() => units.altitude(altM.value, 1))
const climb = computed(() => units.climb(climbMps.value))

/** Tapes: ±55 SVG units around the value. */
const speedTicks = computed(() => {
  const v = speed.value.value
  return v === null ? [] : tapeTicks(v, 5.5, 10, 1, 5).filter((tick) => tick.value >= 0)
})
const altTicks = computed(() => {
  const v = alt.value.value
  return v === null ? [] : tapeTicks(v, 2.2, 25, 5, 10)
})

const modeName = computed(() => vehicle.value?.mode_name ?? null)
const armed = computed(() => vehicle.value?.armed ?? false)
const offline = computed(() => !vehicle.value || vehicle.value.stale)

function rollTick(deg: number) {
  const r = (deg - 90) * (Math.PI / 180)
  const inner = deg % 30 === 0 ? ROLL_RADIUS - 9 : ROLL_RADIUS - 5
  return {
    x1: Math.cos(r) * inner,
    y1: Math.sin(r) * inner,
    x2: Math.cos(r) * ROLL_RADIUS,
    y2: Math.sin(r) * ROLL_RADIUS,
  }
}
</script>

<template>
  <div
    class="relative h-full min-h-0 w-full overflow-hidden rounded-tile bg-[var(--hud-ground)]"
    data-testid="hud"
  >
    <svg
      viewBox="-160 -110 320 220"
      preserveAspectRatio="xMidYMid meet"
      overflow="visible"
      class="absolute inset-0 h-full w-full overflow-visible select-none"
      :class="{ 'opacity-50 grayscale': stale }"
      role="img"
      :aria-label="t('live.hud.ariaLabel')"
      font-family="var(--ff-sans)"
    >
      <defs>
        <clipPath id="hud-heading-clip"><rect x="-100" y="-110" width="200" height="24" /></clipPath>
        <clipPath id="hud-tape-clip"><rect x="-160" y="-60" width="320" height="120" /></clipPath>
      </defs>

      <!-- Horizon, sky, ground and pitch ladder: moved per frame. -->
      <g ref="horizon">
        <!-- Larger than the viewBox: with "meet" the sky and ground also fill
             the margins of a box that is wider or taller than 320 × 220. -->
        <rect x="-1200" y="-1200" width="2400" height="1200" fill="var(--hud-sky)" />
        <rect x="-1200" y="0" width="2400" height="1200" fill="var(--hud-ground)" />
        <line x1="-1200" y1="0" x2="1200" y2="0" stroke="var(--hud-fg)" stroke-width="1.2" />
        <g v-for="deg in LADDER" :key="deg" stroke="var(--hud-fg)" stroke-width="1" fill="var(--hud-fg)">
          <line
            :x1="deg % 10 === 0 ? -26 : -12"
            :x2="deg % 10 === 0 ? 26 : 12"
            :y1="-deg * PX_PER_DEG"
            :y2="-deg * PX_PER_DEG"
            :stroke-dasharray="deg < 0 ? '4 3' : undefined"
          />
          <template v-if="deg % 10 === 0">
            <text :x="-31" :y="-deg * PX_PER_DEG + 3" font-size="8" text-anchor="end" stroke="none">
              {{ Math.abs(deg) }}
            </text>
            <text :x="31" :y="-deg * PX_PER_DEG + 3" font-size="8" stroke="none">{{ Math.abs(deg) }}</text>
          </template>
        </g>
      </g>

      <!-- Roll arc (fixed) and pointer (turns with the vehicle). -->
      <g stroke="var(--hud-fg)" stroke-width="1.2" fill="none">
        <path
          :d="`M ${-ROLL_RADIUS * 0.866} ${-ROLL_RADIUS * 0.5} A ${ROLL_RADIUS} ${ROLL_RADIUS} 0 0 1 ${ROLL_RADIUS * 0.866} ${-ROLL_RADIUS * 0.5}`"
        />
        <line v-for="deg in ROLL_TICKS" :key="deg" v-bind="rollTick(deg)" />
      </g>
      <g ref="pointer">
        <path
          :d="`M 0 ${-ROLL_RADIUS + 1} l -5 9 h 10 z`"
          fill="var(--hud-symbol)"
          stroke="var(--hud-panel)"
          stroke-width="0.8"
        />
      </g>

      <!-- Aircraft symbol (fixed). -->
      <g stroke="var(--hud-symbol)" stroke-width="3" stroke-linecap="round" fill="none">
        <path d="M -46 0 H -18 L -10 8 M 46 0 H 18 L 10 8" />
        <circle r="2" fill="var(--hud-symbol)" stroke="none" />
      </g>

      <!-- Heading tape. -->
      <rect x="-100" y="-110" width="200" height="24" fill="var(--hud-panel)" />
      <g clip-path="url(#hud-heading-clip)">
        <g ref="heading" stroke="var(--hud-fg)" fill="var(--hud-fg)">
          <g v-for="d in HEADING" :key="d">
            <line
              :x1="d * HEADING_PX_PER_DEG"
              :x2="d * HEADING_PX_PER_DEG"
              y1="-86"
              :y2="d % 15 === 0 ? -93 : -89"
              stroke-width="1"
            />
            <text
              v-if="d % 30 === 0"
              :x="d * HEADING_PX_PER_DEG"
              y="-96"
              font-size="8"
              text-anchor="middle"
              stroke="none"
              :font-weight="CARDINAL[wrap360(d)] ? 700 : 400"
            >
              {{ CARDINAL[wrap360(d)] ?? wrap360(d) }}
            </text>
          </g>
        </g>
      </g>
      <rect x="-14" y="-110" width="28" height="11" rx="2" fill="var(--hud-panel)" />
      <text
        ref="headingText"
        x="0"
        y="-101.5"
        font-size="8.5"
        font-weight="600"
        text-anchor="middle"
        fill="var(--hud-fg)"
      >
        —
      </text>

      <!-- Speed tape (left) and altitude tape (right). -->
      <g clip-path="url(#hud-tape-clip)" fill="var(--hud-fg)" stroke="var(--hud-fg)">
        <rect x="-160" y="-60" width="40" height="120" fill="var(--hud-panel)" stroke="none" />
        <g v-for="tick in speedTicks" :key="`s${tick.value}`">
          <line x1="-123" x2="-120" :y1="tick.offset" :y2="tick.offset" stroke-width="1" />
          <text v-if="tick.label" x="-126" :y="tick.offset + 3" font-size="8" text-anchor="end" stroke="none">
            {{ tick.label }}
          </text>
        </g>
        <rect x="120" y="-60" width="40" height="120" fill="var(--hud-panel)" stroke="none" />
        <g v-for="tick in altTicks" :key="`a${tick.value}`">
          <line x1="120" x2="123" :y1="tick.offset" :y2="tick.offset" stroke-width="1" />
          <text v-if="tick.label" x="126" :y="tick.offset + 3" font-size="8" stroke="none">
            {{ tick.label }}
          </text>
        </g>
      </g>
      <g font-size="10" font-weight="700" fill="var(--hud-fg)">
        <rect
          x="-162"
          y="-9"
          width="46"
          height="18"
          rx="3"
          fill="var(--hud-panel)"
          stroke="var(--hud-fg)"
          stroke-width="0.8"
        />
        <text x="-118" y="4" text-anchor="end" data-testid="hud-speed">{{ speed.text }}</text>
        <text x="-140" y="-64" font-size="7" font-weight="500" text-anchor="middle">
          {{ usesAirspeed ? t('live.hud.as') : t('live.hud.gs') }} {{ speed.unit }}
        </text>
        <rect
          x="116"
          y="-9"
          width="46"
          height="18"
          rx="3"
          fill="var(--hud-panel)"
          stroke="var(--hud-fg)"
          stroke-width="0.8"
        />
        <text x="158" y="4" text-anchor="end" data-testid="hud-alt">{{ alt.text }}</text>
        <text x="140" y="-64" font-size="7" font-weight="500" text-anchor="middle">
          {{ t('live.hud.alt') }} {{ alt.unit }}
        </text>
        <text x="140" y="72" font-size="8" font-weight="600" text-anchor="middle" data-testid="hud-climb">
          {{ t('live.hud.vs') }} {{ climb.text }}
        </text>
      </g>

      <!-- Mode and armed state. -->
      <g font-size="10" font-weight="700">
        <rect x="-160" y="88" width="104" height="22" fill="var(--hud-panel)" />
        <text x="-152" y="103" fill="var(--hud-fg)" data-testid="hud-mode">{{ modeName ?? '—' }}</text>
        <rect x="56" y="88" width="104" height="22" fill="var(--hud-panel)" />
        <text
          x="152"
          y="103"
          text-anchor="end"
          :fill="armed ? 'var(--bad)' : 'var(--hud-fg)'"
          data-testid="hud-armed"
        >
          {{ vehicle ? (armed ? t('vehicle.armed') : t('vehicle.disarmed')) : '—' }}
        </text>
      </g>
    </svg>

    <div
      v-if="!hasAttitude || offline"
      class="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-[var(--hud-panel)] px-4 text-center text-[var(--hud-fg)]"
    >
      <p class="m-0 text-body-sm font-semibold">
        {{ vehicle?.stale ? t('live.hud.linkLost') : t('live.hud.emptyTitle') }}
      </p>
      <p v-if="!vehicle" class="m-0 text-caption opacity-80">{{ t('live.hud.emptyDescription') }}</p>
    </div>
    <span
      v-else-if="stale"
      class="absolute top-2 left-1/2 -translate-x-1/2 rounded-pill bg-warn px-2 py-0.5 text-caption font-semibold text-canvas"
    >
      {{ t('live.hud.stale') }}
    </span>
  </div>
</template>
