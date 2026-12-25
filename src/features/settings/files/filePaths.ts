import type { FileError } from '@/services/filesApi'
import { i18n } from '@/i18n'

/**
 * Paths on the vehicle (ADR 0016). ArduPilot shows its card at "/" and other
 * things under names with an "@", such as `@SYS` for status files.
 */
export const CARD = '/'
export const STATUS_FILES = '@SYS'
export const BUILT_IN_FILES = '@ROMFS'
/** Newer firmware lists its log folder under this name, wherever it is. */
const LOG_ALIAS = '@MAV_LOG'

export type PlaceId = 'card' | 'scripts' | 'logs' | 'status' | 'builtIn'

export interface Place {
  id: PlaceId
  /** `null` until the card's folders are known. */
  path: string | null
}

/**
 * Where scripts and logs are. Flight controllers keep both in `/APM`; the
 * simulator and Linux boards use folders of their own.
 */
export function placesFor(cardFolders: readonly string[] | null): Place[] {
  const find = (name: string) => cardFolders?.find((f) => f.toLowerCase() === name)
  const apm = find('apm')
  const logs = apm ? `/${apm}/LOGS` : cardFolders?.includes(LOG_ALIAS) && !find('logs') ? LOG_ALIAS : '/logs'
  return [
    { id: 'card', path: CARD },
    { id: 'scripts', path: cardFolders && (apm ? `/${apm}/scripts` : '/scripts') },
    { id: 'logs', path: cardFolders && logs },
    { id: 'status', path: STATUS_FILES },
    { id: 'builtIn', path: BUILT_IN_FILES },
  ]
}

/** Not on the card, so nothing there can be changed. */
export const isReadOnly = (path: string) => /^\/*@/.test(path)

/** In the folder ArduPilot loads scripts from, or its `modules`. */
export const inScripts = (path: string) => /\/scripts\//i.test(path)
export const isScript = (path: string) => inScripts(path) && /\.lua$/i.test(path)

export const joinPath = (folder: string, name: string) => `${folder.replace(/\/+$/, '')}/${name}`

/** The names below `folder`: "/a" and "/a/b/c.txt" give ["b", "c.txt"]. */
export const namesBelow = (folder: string, path: string) =>
  path.slice(folder.replace(/\/+$/, '').length + 1).split('/')

export interface Crumb {
  /** `null` for a place, which has a translated name. */
  name: string | null
  path: string
}

/** The folders on the way to `path`, starting at the card or an "@" place. */
export function crumbs(path: string): Crumb[] {
  const names = path.split('/').filter((n) => n !== '')
  const root = path.startsWith('/') ? CARD : (names.shift() ?? CARD)
  const out: Crumb[] = [{ name: null, path: root }]
  for (const name of names) out.push({ name, path: joinPath(out.at(-1)!.path, name) })
  return out
}

/** ArduPilot's cards keep other characters in an old code page: they would come back changed. */
const PLAIN = /^[ -~]*$/
const FORBIDDEN = /[\\/:*?"<>|]/

/** Why `name` can't be a new name, for the pilot; `null` if it can. Same rules as the core's `valid_name`. */
export function nameProblem(name: string): string | null {
  const t = i18n.global.t
  if (name === '') return t('files.name.empty')
  if (!PLAIN.test(name)) return t('files.name.ascii')
  if (FORBIDDEN.test(name)) return t('files.name.forbidden')
  if (name.startsWith(' ') || /[. ]$/.test(name)) return t('files.name.ends')
  return null
}

export function fileErrorText(error: FileError): string {
  const t = i18n.global.t
  switch (error.kind) {
    case 'disk':
      return t('files.problem.disk', { message: error.message })
    case 'not_in_place':
      return t('files.problem.not_in_place', { name: error.name })
    case 'refused':
      return error.code === null
        ? t('files.problem.refused')
        : t('files.problem.refusedCode', { code: error.code })
    default:
      return t(`files.problem.${error.kind}`)
  }
}
