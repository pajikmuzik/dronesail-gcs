// Bench guard: every call from the test copy's pages to the Rust core goes through here.
// See README.md. build.sh puts this script before the app's own code.
;(() => {
  // Reading only. A command that isn't listed is blocked, so a new one stays blocked until somebody adds it.
  const READS = new Set([
    ...['get_settings', 'set_settings', 'list_serial_ports', 'open_link', 'close_link'],
    ...['subscribe_gcs', 'subscribe_sitl', 'subscribe_flash', 'subscribe_maps', 'subscribe_attitude'],
    ...['subscribe_updates'],
    ...['subscribe_messages', 'set_page_streams', 'mission_download', 'mission_cancel'],
    ...['params_download', 'params_get', 'param_meta_get', 'osd_menu_read', 'flight_modes'],
    ...['vehicle_files', 'vehicle_files_search', 'vehicle_files_cancel'],
    ...['vehicle_logs', 'vehicle_log_download', 'vehicle_logs_cancel'],
    ...['saved_logs', 'log_open_saved', 'log_close', 'log_series'],
    ...['open_inspector', 'close_inspector', 'inspect_message', 'clear_inspector'],
    ...['tile_cache_info', 'report_start', 'quicktune_offer', 'open_log_folder'],
  ])
  // These write, arm, move or reboot. They go only to a simulator on this computer: exactly one link, TCP to
  // 127.0.0.1, and no serial port opened since the app started. Over USB or UDP the guard stays read-only.
  const SIMULATOR_ONLY = new Set(['params_set', 'vehicle_action', 'mission_upload'])
  // Actions no script needs, not even against a simulator.
  const NEVER = new Set(['emergency_stop', 'force_arm', 'reboot_to_bootloader'])
  // Answers the scripts may ask for again.
  const KEPT = new Set([
    ...['params_download', 'params_get', 'mission_download', 'osd_menu_read', 'list_serial_ports'],
    ...['vehicle_logs', 'vehicle_files', 'saved_logs'],
  ])
  const MAX_BEATS = 20000

  const bench = { snapshot: null, calls: [], blocked: [], beats: [], kept: {} }
  window.__bench = bench
  let serialOpened = false

  const toSimulator = () => {
    const links = bench.snapshot?.links ?? []
    const config = links[0]?.config
    return !serialOpened && links.length === 1 && config?.kind === 'tcp' && config.host === '127.0.0.1'
  }
  const allowed = (cmd, args) => {
    if (cmd === 'vehicle_action' && NEVER.has(args?.request?.action?.kind)) return false
    return READS.has(cmd) || (SIMULATOR_ONLY.has(cmd) && toSimulator())
  }

  const invoke = window.__TAURI_INTERNALS__.invoke
  window.__guard = async (cmd, args, options) => {
    if (cmd === 'open_link' && args?.request?.config?.kind === 'serial') serialOpened = true
    if (!allowed(cmd, args)) {
      bench.blocked.push({ t: Date.now(), cmd, args: JSON.stringify(args ?? null).slice(0, 200) })
      throw { kind: 'io', message: 'blocked by the bench guard: ' + cmd }
    }
    if (cmd === 'subscribe_gcs') {
      const channel = args.onSnapshot
      const deliver = channel.onmessage
      channel.onmessage = (snapshot) => {
        bench.snapshot = snapshot
        bench.beats.push(Date.now())
        if (bench.beats.length > MAX_BEATS) bench.beats.shift()
        deliver(snapshot)
      }
    }
    const call = { t: Date.now(), cmd }
    if (SIMULATOR_ONLY.has(cmd)) call.full = args
    if (!cmd.startsWith('subscribe')) call.args = JSON.stringify(args ?? null).slice(0, 160)
    bench.calls.push(call)
    try {
      const answer = await invoke(cmd, args, options)
      if (answer?.outcome) call.outcome = answer.outcome
      if (KEPT.has(cmd)) bench.kept[cmd + (args?.missionType ?? '')] = answer
      return answer
    } catch (error) {
      call.error = JSON.stringify(error)?.slice(0, 300)
      throw error
    } finally {
      call.ms = Date.now() - call.t
    }
  }
})()
