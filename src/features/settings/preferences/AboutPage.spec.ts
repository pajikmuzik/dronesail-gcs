import { afterEach, describe, expect, it, vi } from 'vitest'
import { DOMWrapper, enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { mountWithApp } from '@/test/utils'
import AboutPage from './AboutPage.vue'
import { loadThirdParty } from './thirdParty'

enableAutoUnmount(afterEach)

async function mountPage() {
  const packages = await loadThirdParty()
  const wrapper = mountWithApp(AboutPage, { attachTo: document.body })
  const rows = () => wrapper.findAll('[data-testid="third-party"]')
  await vi.waitFor(() => expect(rows()).toHaveLength(packages.length))
  return { wrapper, rows }
}
const licenceText = () => new DOMWrapper(document.body).find('[data-testid="licence-text"]').text()

describe('AboutPage', () => {
  it('names the licence, the lack of warranty and the data of others', async () => {
    const { wrapper } = await mountPage()
    expect(wrapper.text()).toContain('GNU General Public License, version 3 or any later version')
    expect(wrapper.text()).toContain('NO WARRANTY')
    expect(wrapper.text()).toContain('ArduPilot, GPL-3.0')
    expect(wrapper.text()).toContain('OpenStreetMap contributors')
  })

  it('shows the whole GPL', async () => {
    const { wrapper } = await mountPage()
    await wrapper.get('[data-testid="read-licence"]').trigger('click')
    await vi.waitFor(() => expect(licenceText()).toContain('TERMS AND CONDITIONS'))
  })

  it('finds a package and shows its own licence text', async () => {
    const { wrapper, rows } = await mountPage()
    await wrapper.get('input').setValue('MapLibre-GL')
    expect(rows().length).toBeLessThan(5)
    await rows()
      .find((row) => /^maplibre-gl \d/.test(row.text()))!
      .trigger('click')
    await flushPromises()
    expect(licenceText()).toContain('MapLibre contributors')
    await wrapper.get('input').setValue('no such package')
    expect(rows()).toHaveLength(0)
    expect(wrapper.text()).toContain('No package matches.')
  })

  it('has a name, version, licence and text for every package', async () => {
    const packages = await loadThirdParty()
    expect(packages.length).toBeGreaterThan(300)
    for (const p of packages) {
      expect(p.name && p.version && p.licence && p.text, `${p.name} ${p.version}`).toBeTruthy()
    }
  })
})
