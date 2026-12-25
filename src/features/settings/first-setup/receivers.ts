import type { WantedValue } from '../shared/reviewValues'

/** Receiver types and the port settings each needs (step 3 of the guide). */
type ParamOf = (name: string) => number | null

export const RECEIVERS = ['elrs_mavlink', 'crsf', 'serial', 'pin'] as const
export type Receiver = (typeof RECEIVERS)[number]

/** `SERIALn_PROTOCOL`. */
const Protocol = { None: -1, MavLink1: 1, MavLink2: 2, RcInput: 23 } as const
/** `SERIALn_BAUD` 460 = 460800, the rate of ELRS in MAVLink mode. */
const BAUD_460800 = 460
/** `RSSI_TYPE`. */
const Rssi = { ReceiverProtocol: 3, TelemetryRadio: 5 } as const
/** `RC_OPTIONS` bit 13: 420000 baud for ELRS. */
export const ELRS_420K = 1 << 13

/** Serial ports the vehicle has, without the USB port. */
export const pickablePorts = (param: ParamOf): number[] =>
  Array.from({ length: 9 }, (_, i) => i + 1).filter((n) => param(`SERIAL${n}_PROTOCOL`) !== null)
export const rcInputPorts = (param: ParamOf): number[] =>
  pickablePorts(param).filter((n) => param(`SERIAL${n}_PROTOCOL`) === Protocol.RcInput)
/** The port talks MAVLink now, so it may carry the link this app uses. */
export const mayBeOwnLink = (param: ParamOf, port: number) => {
  const now = param(`SERIAL${port}_PROTOCOL`)
  return now === Protocol.MavLink1 || now === Protocol.MavLink2
}

export function receiverValues(
  receiver: Receiver,
  port: number,
  elrs420k: boolean,
  param: ParamOf,
): WantedValue[] {
  if (receiver === 'pin') return []
  if (receiver === 'elrs_mavlink')
    return [
      { name: `SERIAL${port}_PROTOCOL`, value: Protocol.MavLink2 },
      { name: `SERIAL${port}_BAUD`, value: BAUD_460800 },
      { name: 'RSSI_TYPE', value: Rssi.TelemetryRadio },
    ]
  const wanted: WantedValue[] = [
    // ArduPilot reads the receiver from one port only, so the others are freed first.
    ...rcInputPorts(param)
      .filter((n) => n !== port)
      .map((n) => ({ name: `SERIAL${n}_PROTOCOL`, value: Protocol.None as number })),
    { name: `SERIAL${port}_PROTOCOL`, value: Protocol.RcInput },
    { name: 'RSSI_TYPE', value: Rssi.ReceiverProtocol },
  ]
  const options = param('RC_OPTIONS')
  if (receiver === 'crsf' && elrs420k && options !== null)
    wanted.push({ name: 'RC_OPTIONS', value: options | ELRS_420K })
  return wanted
}
