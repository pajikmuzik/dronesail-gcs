import { describe, expect, it } from 'vitest'
import { decodeDeviceId } from './decodeDeviceId'

describe('decodeDeviceId', () => {
  it('decodes the SITL accelerometer ID', () => {
    // INS_ACC_ID on ArduPilot SITL: 0x2A0204.
    expect(decodeDeviceId(2753028, 'imu')).toEqual({
      raw: 2753028,
      busType: 'sitl',
      bus: 0,
      address: 2,
      devtype: 0x2a,
      device: 'SITL',
    })
  })

  it('decodes an SPI IMU and an I2C compass on an external bus', () => {
    // ICM42688 on SPI bus 1, device 0: devtype 0x34, address 0, bus 1, type 2.
    const imu = decodeDeviceId((0x34 << 16) | (0 << 8) | (1 << 3) | 2, 'imu')
    expect(imu).toMatchObject({ busType: 'spi', bus: 1, address: 0, device: 'ICM42688' })
    // IST8310 at 0x0E on I2C bus 2.
    const mag = decodeDeviceId((0x0a << 16) | (0x0e << 8) | (2 << 3) | 1, 'compass')
    expect(mag).toMatchObject({ busType: 'i2c', bus: 2, address: 0x0e, device: 'IST8310' })
  })

  it('reads a DroneCAN ID as node and sensor index, never as a chip', () => {
    // SITL's DroneCAN compass, COMPASS_DEV_ID 97539: node 125, first sensor.
    expect(decodeDeviceId(97539, 'compass')).toMatchObject({
      busType: 'dronecan',
      address: 125,
      devtype: 1,
      device: null,
    })
  })

  it('keeps an unknown device type as a number and rejects non-IDs', () => {
    expect(decodeDeviceId((0x7f << 16) | (0x76 << 8) | 1, 'baro')).toMatchObject({
      device: null,
      devtype: 0x7f,
    })
    for (const raw of [0, -5, 1.5, 0x1_000_000, null]) expect(decodeDeviceId(raw, 'imu')).toBeNull()
  })
})
