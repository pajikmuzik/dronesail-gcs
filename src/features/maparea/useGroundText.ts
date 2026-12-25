import { useUnits } from '@/composables/useUnits'
import type { MapBounds } from '@/services/offlineMapsApi'
import { groundSize } from './areaBounds'

/** "20.0 × 19.9 km": an area's size on the ground, always short enough for one line. */
export function useGroundText() {
  const units = useUnits()
  const side = (metres: number) => {
    const { text, value, unit } = units.distance(metres)
    const digits = value === null || !text.includes('.') || value >= 100 ? 0 : 1
    return { text: value === null ? text : value.toFixed(digits), unit }
  }
  return (bounds: MapBounds) => {
    const { width_m, height_m } = groundSize(bounds)
    const [w, h] = [side(width_m), side(height_m)]
    return w.unit === h.unit ? `${w.text} × ${h.text} ${h.unit}` : `${w.text} ${w.unit} × ${h.text} ${h.unit}`
  }
}
