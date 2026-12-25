/**
 * True when running inside the Tauri webview. In a plain browser (`npm run
 * dev` without Tauri) and in unit tests there is no IPC bridge, and services
 * fall back to local defaults instead of failing.
 */
export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}
