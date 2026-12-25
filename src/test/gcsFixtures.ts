import type { LinkInfo, StatusMessage, VehicleInfo, VehicleTelemetry } from '@/services/gcsApi'
import { useGcsStore } from '@/stores/gcs'

type Gps = NonNullable<VehicleTelemetry['gps']>

/** A healthy 3D fix of the first GPS. */
export function gps(patch: Partial<Gps> = {}): Gps {
  return {
    fix: 'fix3d',
    satellites: 12,
    hdop: 0.8,
    vdop: 1,
    h_acc_m: null,
    v_acc_m: null,
    lat_deg: -35.3632,
    lon_deg: 149.1652,
    alt_msl_m: 230.5,
    groundspeed_mps: 0,
    course_deg: null,
    age_ms: 0,
    ...patch,
  }
}

/** A connected TCP link carrying vehicle 1. */
export function link(patch: Partial<LinkInfo> = {}): LinkInfo {
  return {
    id: 1,
    name: 'TCP 127.0.0.1:5760',
    config: { kind: 'tcp', host: '127.0.0.1', port: 5760 },
    stream_profile: 'normal',
    state: 'connected',
    error: null,
    retry_in_ms: null,
    stats: {
      rx_bytes_per_s: 2400,
      tx_bytes_per_s: 120,
      rx_frames: 500,
      tx_frames: 20,
      lost_frames: 0,
      crc_errors: 0,
      quality_pct: 92.4,
      last_rx_age_ms: 40,
      radio: null,
    },
    vehicle_sysids: [1],
    ...patch,
  }
}

export function vehicle(patch: Partial<VehicleInfo> = {}): VehicleInfo {
  return {
    system_id: 1,
    component_id: 1,
    class: 'copter',
    mav_type: 2,
    armed: false,
    custom_mode: 5,
    mode_name: 'LOITER',
    system_status: 'standby',
    heartbeat_age_ms: 300,
    stale: false,
    links: [1],
    firmware_version: '4.6.2',
    board_id: 1063,
    unique_id: '01ab',
    peripherals: [],
    telemetry: telemetry(),
    mission_transfer: null,
    param_transfer: null,
    param_revision: null,
    log_transfer: null,
    file_transfer: null,
    reboots: 0,
    starting: false,
    restart_unknown: false,
    calibration: { accel: null, compass: null },
    ...patch,
  }
}

/** No telemetry topic received yet. */
export function telemetry(patch: Partial<VehicleTelemetry> = {}): VehicleTelemetry {
  return {
    attitude: null,
    position: null,
    vfr: null,
    gps: null,
    battery: null,
    health: null,
    ekf: null,
    rc: null,
    home: null,
    mission: null,
    nav: null,
    vibration: null,
    wind: null,
    terrain: null,
    power: null,
    guided_target: null,
    gps2: null,
    imus: [],
    compasses: [],
    servo: null,
    rangefinders: [],
    optical_flow: null,
    ...patch,
  }
}

/**
 * Shows these vehicles with the first of them active. The store keeps the
 * vehicle in use, so for a moment the first one is alone, as after a reconnect.
 */
export function showFirstActive(vehicles: VehicleInfo[]): void {
  const gcs = useGcsStore()
  const show = (shown: VehicleInfo[]) => {
    gcs.snapshot = { ...gcs.snapshot, links: gcs.links.length ? gcs.links : [link()], vehicles: shown }
    return gcs.activeVehicle
  }
  show(vehicles.slice(0, 1))
  show(vehicles)
}

/** What the QuickTune script says at a time (in ms); that is its `seq` too. */
export function tuneMessage(text: string, at: number, patch: Partial<StatusMessage> = {}): StatusMessage {
  return {
    seq: at,
    system_id: 1,
    component_id: 1,
    severity: 'info',
    text,
    count: 1,
    first_unix_ms: at,
    last_unix_ms: at,
    vehicle_boot_ms: null,
    ...patch,
  }
}
