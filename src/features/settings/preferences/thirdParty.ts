/** One open-source package in the app. */
export interface ThirdPartyPackage {
  name: string
  version: string
  licence: string
  /** Full licence text, as the package ships it. */
  text: string
}

/** The list written by `npm run licences`. Loaded only when it is shown. */
export async function loadThirdParty(): Promise<ThirdPartyPackage[]> {
  const { default: list } = await import('@/assets/third-party.json')
  const rows = list.packages as [string, string, string, number][]
  return rows.map(([name, version, licence, text]) => ({
    name,
    version,
    licence,
    text: list.texts[text] ?? '',
  }))
}

export async function loadLicence(): Promise<string> {
  return (await import('../../../../LICENSE?raw')).default
}
