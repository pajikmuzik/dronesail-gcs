import './app/systemLanguage'
import { createApp } from 'vue'
import { createPinia } from 'pinia'
import 'maplibre-gl/dist/maplibre-gl.css'
import './styles/main.css'
import App from './App.vue'
import { router } from './app/router'
import { i18n } from './i18n'
import { useSettingsStore } from './stores/settings'
import { useArmingReportStore } from './stores/armingReport'
import { useGcsStore } from './stores/gcs'
import { useFirmwareStore } from './stores/firmware'
import { useOfflineMapsStore } from './stores/offlineMaps'
import { markShown } from './app/startMarks'

const app = createApp(App)
app.use(createPinia())
app.use(i18n)
app.use(router)

// Load settings (and with them the theme) before the first paint where possible.
void useSettingsStore()
  .load()
  .finally(() => {
    app.mount('#app')
    markShown()
  })
// Mirror the core's links and vehicles for the app's whole lifetime.
void useGcsStore().start()
// Notice every change of the arming checks, on whichever page it is made.
useArmingReportStore()
// A flash goes on when the window is reloaded, so follow it from the start.
void useFirmwareStore().follow()
// So does the download of a map area; the map also needs to know the areas.
void useOfflineMapsStore().follow()
