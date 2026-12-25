import { setWorkerUrl } from 'maplibre-gl'
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url'

/**
 * MapLibre derives its worker URL from `import.meta.url`, which breaks in two
 * ways here: Vite's dependency pre-bundling moves the main file away from the
 * worker in dev, and in the packaged app the page is served from
 * `tauri://localhost`, for which MapLibre returns no worker URL at all. The
 * worker file is self-contained, so ship it as a bundled asset and point
 * MapLibre at it explicitly. Call once before creating a map.
 */
export function configureMapLibre() {
  setWorkerUrl(workerUrl)
}
