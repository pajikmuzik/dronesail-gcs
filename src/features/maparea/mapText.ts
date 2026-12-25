import type { MapAreaError } from '@/services/offlineMapsApi'
import { fileSize } from '@/features/logs/logText'
import { i18n } from '@/i18n'

/** What went wrong with an offline map, and what to do about it. */
export function mapErrorText(error: MapAreaError): string {
  const { t } = i18n.global
  switch (error.kind) {
    case 'too_large':
      return t('offlineMaps.error.too_large', { size: fileSize(error.max_bytes) })
    case 'not_enough_space':
      return t('offlineMaps.error.not_enough_space', {
        needed: fileSize(error.needed_bytes),
        free: fileSize(error.free_bytes),
      })
    case 'network':
    case 'bad_source':
    case 'file':
      return t(`offlineMaps.error.${error.kind}`, { message: error.message })
    default:
      return t(`offlineMaps.error.${error.kind}`)
  }
}
