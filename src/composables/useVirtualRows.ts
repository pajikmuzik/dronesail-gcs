import { computed, onBeforeUnmount, onMounted, ref, type Ref } from 'vue'

export interface RowRange {
  /** First rendered row. */
  start: number
  /** One past the last rendered row. */
  end: number
}

/**
 * Rows to render for a scroll position: the visible ones plus `overscan`
 * on each side, so fast scrolling does not show blank rows.
 */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  rowHeight: number,
  count: number,
  overscan = 8,
): RowRange {
  if (count === 0 || rowHeight <= 0) return { start: 0, end: 0 }
  const first = Math.floor(Math.max(0, scrollTop) / rowHeight)
  const visible = Math.ceil(Math.max(0, viewportHeight) / rowHeight) + 1
  const start = Math.max(0, Math.min(count - 1, first) - overscan)
  const end = Math.min(count, first + visible + overscan)
  return { start, end }
}

/**
 * Windowing for a long list with fixed-height rows inside `container`
 * (which must scroll): only the rows near the viewport are rendered.
 */
export function useVirtualRows(container: Ref<HTMLElement | null>, count: Ref<number>, rowHeight: number) {
  const scrollTop = ref(0)
  const viewport = ref(0)
  let observer: ResizeObserver | null = null

  function onScroll() {
    scrollTop.value = container.value?.scrollTop ?? 0
  }

  onMounted(() => {
    const el = container.value
    if (!el) return
    viewport.value = el.clientHeight
    el.addEventListener('scroll', onScroll, { passive: true })
    if (typeof ResizeObserver !== 'undefined') {
      observer = new ResizeObserver(() => (viewport.value = el.clientHeight))
      observer.observe(el)
    }
  })
  onBeforeUnmount(() => {
    container.value?.removeEventListener('scroll', onScroll)
    observer?.disconnect()
  })

  const range = computed(() => visibleRange(scrollTop.value, viewport.value || 600, rowHeight, count.value))
  const totalHeight = computed(() => count.value * rowHeight)
  const offset = computed(() => range.value.start * rowHeight)

  /** Back to the top, e.g. when the filter changes. */
  function reset() {
    if (container.value) container.value.scrollTop = 0
    scrollTop.value = 0
  }

  return { range, totalHeight, offset, reset }
}
