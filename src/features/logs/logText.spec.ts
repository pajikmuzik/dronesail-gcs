import { describe, expect, it } from 'vitest'
import { axisText, eventText, eventTone, fileSize, logTime, unitText, valueText } from './logText'

describe('logText', () => {
  it('names events and errors, and shows unknown ones by number', () => {
    expect(eventText({ kind: 'event', id: 10 })).toBe('Armed')
    expect(eventText({ kind: 'event', id: 200 })).toBe('Event 200')
    expect(eventText({ kind: 'error', subsystem: 12, code: 1 })).toBe('Crash check: crash detected')
    expect(eventText({ kind: 'error', subsystem: 6, code: 1 })).toBe('Battery failsafe: triggered')
    expect(eventText({ kind: 'error', subsystem: 6, code: 0 })).toBe('Battery failsafe: resolved')
    expect(eventText({ kind: 'error', subsystem: 99, code: 7 })).toBe('Error 99: code 7')
  })

  it('reads the code of a refused mode and of an EKF switch as a number, not as "resolved"', () => {
    expect(eventText({ kind: 'error', subsystem: 10, code: 0 })).toBe('Mode 0 was refused')
    expect(eventTone({ kind: 'error', subsystem: 10, code: 0 })).toBe('bad')
    expect(eventText({ kind: 'error', subsystem: 24, code: 0 })).toBe('EKF switched to core 0')
    expect(eventTone({ kind: 'error', subsystem: 24, code: 0 })).toBe('warn')
    expect(eventTone({ kind: 'error', subsystem: 6, code: 0 })).toBe('neutral')
  })

  it('shows units, also those with a dot or a slash', () => {
    expect(unitText('deg/s')).toBe('°/s')
    expect(unitText('degheading')).toBe('°')
    expect(unitText('N.m')).toBe('N.m')
    expect(unitText(null)).toBe('')
  })

  it('formats times, sizes and values; unknown is "—"', () => {
    expect(logTime(59.96, 1)).toBe('1:00.0')
    expect(logTime(3723)).toBe('1:02:03')
    expect(fileSize(43_210_000)).toBe('43 MB')
    expect(fileSize(null)).toBe('—')
    expect(valueText(null)).toBe('—')
    expect(valueText(-3.14159)).toBe('-3.142')
    expect(valueText(1200)).toBe('1200')
    expect(valueText(0)).toBe('0')
    expect([axisText(0.0025, 0.0005), axisText(2.5, 2.5), axisText(20, 10)]).toEqual(['0.0025', '2.5', '20'])
  })
})
