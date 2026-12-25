import { useI18n } from 'vue-i18n'
import { useUnits } from '@/composables/useUnits'
import type { MissionItem } from '@/services/gcsApi'
import { CMD, commandDef } from './missionCommands'

const FENCE_KEYS: Record<number, string> = {
  [CMD.FENCE_RETURN_POINT]: 'fenceReturn',
  [CMD.FENCE_POLYGON_INCLUSION]: 'fencePolygonInclusion',
  [CMD.FENCE_POLYGON_EXCLUSION]: 'fencePolygonExclusion',
  [CMD.FENCE_CIRCLE_INCLUSION]: 'fenceCircleInclusion',
  [CMD.FENCE_CIRCLE_EXCLUSION]: 'fenceCircleExclusion',
  [CMD.RALLY_POINT]: 'rallyPoint',
}

/** Names and one-line summaries of plan items. */
export function useItemText() {
  const { t } = useI18n()
  const units = useUnits()

  function commandName(command: number): string {
    const key = commandDef(command)?.key ?? FENCE_KEYS[command]
    return key ? t(`plan.commands.${key}`) : t('plan.commands.unknown', { id: command })
  }

  /** "30 m above home", for items with an altitude. */
  function altitudeText(item: MissionItem): string {
    const alt = units.altitude(item.alt_m)
    return t('plan.list.altitude', { value: alt.text, unit: alt.unit, frame: t(`plan.frames.${item.frame}`) })
  }

  /** The most telling detail of a mission item. */
  function missionDetail(item: MissionItem): string {
    switch (item.command) {
      case CMD.DO_JUMP:
        return t('plan.list.jump', { target: item.param1 ?? '—', repeat: item.param2 ?? '—' })
      case CMD.DO_CHANGE_SPEED: {
        const s = units.speed(item.param2)
        return `${s.text} ${s.unit}`
      }
      case CMD.DELAY:
      case CMD.CONDITION_DELAY:
        return t('plan.list.seconds', { value: item.param1 ?? '—' })
      case CMD.DO_SET_SERVO:
        return t('plan.list.servo', { servo: item.param1 ?? '—', pwm: item.param2 ?? '—' })
      case CMD.RETURN_TO_LAUNCH:
        return ''
    }
    return item.frame === 'mission' ? '' : altitudeText(item)
  }

  return { commandName, altitudeText, missionDetail }
}
