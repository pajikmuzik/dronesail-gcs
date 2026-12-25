import { describe, expect, it } from 'vitest'
import {
  crumbs,
  fileErrorText,
  isReadOnly,
  isScript,
  joinPath,
  namesBelow,
  nameProblem,
  placesFor,
} from './filePaths'

const paths = (folders: string[] | null) => Object.fromEntries(placesFor(folders).map((p) => [p.id, p.path]))

describe('places', () => {
  it('finds scripts and logs in APM on a flight controller', () => {
    expect(paths(['APM', '@SYS'])).toMatchObject({ scripts: '/APM/scripts', logs: '/APM/LOGS' })
  })
  it('finds them at the top in the simulator', () => {
    expect(paths(['scripts', 'logs', '@MAV_LOG'])).toMatchObject({ scripts: '/scripts', logs: '/logs' })
  })
  it('uses the alias for logs kept elsewhere', () => {
    expect(paths(['@MAV_LOG']).logs).toBe('@MAV_LOG')
  })
  it('does not guess before the card was read', () => {
    expect(paths(null)).toMatchObject({ card: '/', scripts: null, logs: null, status: '@SYS' })
  })
})

describe('paths', () => {
  it('joins at the top and below', () => {
    expect(joinPath('/', 'a')).toBe('/a')
    expect(joinPath('/a', 'b')).toBe('/a/b')
    expect(joinPath('@SYS', 'b')).toBe('@SYS/b')
  })
  it('gives the names below a folder', () => {
    expect(namesBelow('/APM/scripts', '/APM/scripts/modules/x.lua')).toEqual(['modules', 'x.lua'])
    expect(namesBelow('/', '/x.lua')).toEqual(['x.lua'])
  })
  it('gives each folder on the way', () => {
    expect(crumbs('/APM/scripts').map((c) => c.path)).toEqual(['/', '/APM', '/APM/scripts'])
    expect(crumbs('@ROMFS/scripts').map((c) => c.path)).toEqual(['@ROMFS', '@ROMFS/scripts'])
  })
  it('knows what cannot be changed, also behind a slash', () => {
    expect(isReadOnly('@SYS')).toBe(true)
    expect(isReadOnly('/@PARAM/param.pck')).toBe(true)
    expect(isReadOnly('/APM/a@b')).toBe(false)
  })
  it('tells scripts from other files', () => {
    expect(isScript('/APM/scripts/modules/x.LUA')).toBe(true)
    expect(isScript('/APM/scripts/x.txt')).toBe(false)
    expect(isScript('/APM/x.lua')).toBe(false)
  })
})

describe('names', () => {
  it.each(['a.lua', '.hidden', 'with space.txt', 'a-b_c(1)'])('takes %j', (name) => {
    expect(nameProblem(name)).toBeNull()
  })
  it.each(['', ' a', 'a ', 'a.', '..', 'a/b', 'a\\b', 'a:b', 'a|b', 'let.čaj'])('refuses %j', (name) => {
    expect(nameProblem(name)).not.toBeNull()
  })
  it('shows the characters that cannot be used', () => {
    expect(nameProblem('a|b')).toContain('< > |')
  })
})

it('has a text for a refusal with and without a code', () => {
  expect(fileErrorText({ kind: 'refused', code: 13 })).toContain('13')
  expect(fileErrorText({ kind: 'refused', code: null })).not.toContain('null')
})
