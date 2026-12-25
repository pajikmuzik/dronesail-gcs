import { effectScope } from 'vue'
import { describe, expect, it } from 'vitest'
import { useLatest } from './useLatest'

describe('useLatest', () => {
  it('runs one job at a time and only the newest of the waiting ones', async () => {
    const release: (() => void)[] = []
    const scope = effectScope()
    const request = scope.run(() =>
      useLatest(async () => {
        await new Promise<void>((resolve) => release.push(resolve))
      }),
    )!
    const first = request()
    void request()
    void request()
    expect(release).toHaveLength(1)
    release[0]!()
    await new Promise((r) => setTimeout(r))
    // Three requests, two runs.
    expect(release).toHaveLength(2)
    release[1]!()
    await first
    expect(release).toHaveLength(2)

    // Nothing more once the view is gone.
    const last = request()
    void request()
    scope.stop()
    release[2]!()
    await last
    expect(release).toHaveLength(3)
  })

  it('goes on after a failure', async () => {
    let runs = 0
    const request = effectScope().run(() =>
      useLatest(async () => {
        if (++runs === 1) throw new Error('lost')
      }),
    )!
    await expect(request()).rejects.toThrow('lost')
    await request()
    expect(runs).toBe(2)
  })
})
