import type { VehicleClass } from '@/services/gcsApi'

/** Which flight controls a vehicle family gets (mirrors `gcs-core::actions`). */
export interface ActionSet {
  takeoff: boolean
  /** Plane: TAKEOFF mode climbs to `TKOFF_ALT`; the altitude field is unused. */
  takeoffUsesParam: boolean
  land: boolean
  hold: boolean
  rtl: boolean
  flyTo: boolean
  changeAltitude: boolean
}

export function actionsFor(vehicleClass: VehicleClass): ActionSet {
  const flyer = vehicleClass === 'copter' || vehicleClass === 'plane' || vehicleClass === 'quad_plane'
  const ground = vehicleClass === 'rover' || vehicleClass === 'boat'
  const ardupilot = flyer || ground
  return {
    takeoff: flyer,
    takeoffUsesParam: vehicleClass === 'plane',
    land: vehicleClass === 'copter' || vehicleClass === 'quad_plane',
    hold: ground,
    rtl: ardupilot,
    flyTo: ardupilot,
    changeAltitude: flyer,
  }
}
