import { describe, expect, it } from 'vitest'
import { formatBytes, formatRate, linkConfigName } from './linkText'

describe('link text', () => {
  it('names links like the core does', () => {
    expect(linkConfigName({ kind: 'tcp', host: '127.0.0.1', port: 5760 })).toBe('TCP 127.0.0.1:5760')
    expect(linkConfigName({ kind: 'serial', port: '/dev/cu.usbmodem1101', baud: 115200 })).toBe(
      'cu.usbmodem1101 · 115200',
    )
    expect(linkConfigName({ kind: 'serial', port: 'COM7', baud: 57600 })).toBe('COM7 · 57600')
    expect(linkConfigName({ kind: 'udp_listen', bind_host: '0.0.0.0', port: 14550 })).toBe('UDP :14550')
  })

  it('shows unknown values as a dash, never 0', () => {
    expect(formatRate(null)).toBe('—')
    expect(formatBytes(null)).toBe('—')
    expect(formatRate(830)).toBe('830 B/s')
    expect(formatRate(12_400)).toBe('12.4 kB/s')
    expect(formatBytes(3_200_000)).toBe('3.2 MB')
  })
})
