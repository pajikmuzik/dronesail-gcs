/**
 * ArduPilot sensor device IDs (`INS_ACC_ID`, `COMPASS_DEV_ID`, `BARO1_DEVID`,
 * `ARSPD_DEVID` …), decoded.
 *
 * The ID packs four fields (`AP_HAL::Device::DeviceStructure`,
 * `libraries/AP_HAL/Device.h`): bus type (bits 0–2), bus number (3–7),
 * address on the bus (8–15) and a device type (16–23) whose meaning depends
 * on the sensor class. The device type tables below are copied from
 * `AP_InertialSensor_Backend.h`, `AP_Compass_Backend.h`, `AP_Baro_Backend.h`
 * and `AP_Airspeed_Backend.h` (ArduPilot master, 2026-12). An unknown device
 * type shows its number instead of a guessed name.
 *
 * On DroneCAN the address is the node ID and the device type is the
 * sensor's index on that node plus one (`AP_Compass_DroneCAN` and friends
 * build it with `make_bus_id(BUS_TYPE_UAVCAN, driver, node, sensor_id + 1)`),
 * so it is never looked up in a table.
 */

export type SensorClass = 'imu' | 'compass' | 'baro' | 'airspeed'

/** `AP_HAL::Device::BusType`, in value order. ArduPilot calls DroneCAN "UAVCAN" here. */
export const BUS_TYPES = ['unknown', 'i2c', 'spi', 'dronecan', 'sitl', 'msp', 'serial', 'wspi'] as const
export type BusType = (typeof BUS_TYPES)[number]

export interface DeviceId {
  raw: number
  busType: BusType
  bus: number
  /** I2C address, SPI device number, DroneCAN node ID, … */
  address: number
  devtype: number
  /** The chip, from the device type table; `null` when the table has no entry (or on DroneCAN). */
  device: string | null
}

const IMU: Record<number, string> = {
  0x09: 'BMI160',
  0x10: 'L3G4200D',
  0x11: 'LSM303D',
  0x12: 'BMA180',
  0x13: 'MPU6000',
  0x16: 'MPU9250',
  0x17: 'IIS328DQ',
  0x18: 'LSM9DS1',
  0x21: 'MPU6000',
  0x22: 'L3GD20',
  0x24: 'MPU9250',
  0x25: 'I3G4250D',
  0x26: 'LSM9DS1',
  0x27: 'ICM20789',
  0x28: 'ICM20689',
  0x29: 'BMI055',
  0x2a: 'SITL',
  0x2b: 'BMI088',
  0x2c: 'ICM20948',
  0x2d: 'ICM20648',
  0x2e: 'ICM20649',
  0x2f: 'ICM20602',
  0x30: 'ICM20601',
  0x31: 'ADIS1647x',
  0x32: 'Serial',
  0x33: 'ICM40609',
  0x34: 'ICM42688',
  0x35: 'ICM42605',
  0x36: 'ICM40605',
  0x37: 'IIM42652',
  0x38: 'BMI270',
  0x39: 'BMI085',
  0x3a: 'ICM42670',
  0x3b: 'ICM45686',
  0x3c: 'SCHA63T',
  0x3d: 'IIM42653',
  0x3e: 'LSM6DSV16X',
  0x3f: 'ASM330',
  0x40: 'ADIS16607',
  0x41: 'SCH16T',
  0x42: 'LSM6DSV32X',
  0x43: 'LSM6DSK320X',
  0x44: 'ICM56686',
}

const COMPASS: Record<number, string> = {
  0x01: 'HMC5883',
  0x02: 'LSM303D',
  0x04: 'AK8963',
  0x05: 'BMM150',
  0x06: 'LSM9DS1',
  0x07: 'HMC5883',
  0x08: 'LIS3MDL',
  0x09: 'AK09916',
  0x0a: 'IST8310',
  0x0b: 'ICM20948',
  0x0c: 'MMC3416',
  0x0d: 'QMC5883L',
  0x0e: 'MAG3110',
  0x0f: 'SITL',
  0x10: 'IST8308',
  0x11: 'RM3100',
  0x12: 'RM3100',
  0x13: 'MMC5983',
  0x14: 'AK09918',
  0x15: 'AK09915',
  0x16: 'QMC5883P',
  0x17: 'BMM350',
  0x18: 'IIS2MDC',
  0x1a: 'AF9838',
  0x1b: 'AK09940A',
}

const BARO: Record<number, string> = {
  0x01: 'SITL',
  0x02: 'BMP085',
  0x03: 'BMP280',
  0x04: 'BMP388',
  0x05: 'DPS280',
  0x06: 'DPS310',
  0x07: 'FBM320',
  0x08: 'ICM20789',
  0x09: 'Keller LD',
  0x0a: 'LPS2xH',
  0x0b: 'MS5611',
  0x0c: 'SPL06',
  0x0d: 'DroneCAN',
  0x0e: 'MSP',
  0x0f: 'ICP101xx',
  0x10: 'ICP201xx',
  0x11: 'MS5607',
  0x12: 'MS5837-30BA',
  0x13: 'MS5637',
  0x14: 'BMP390',
  0x15: 'BMP581',
  0x16: 'SPA06',
  0x17: 'AUAV',
  0x18: 'MS5837-02BA',
}

const AIRSPEED: Record<number, string> = {
  0x01: 'SITL',
  0x02: 'MS4525',
  0x03: 'MS5525',
  0x04: 'DLVR',
  0x05: 'MSP',
  0x06: 'SDP3x',
  0x07: 'DroneCAN',
  0x08: 'Analog',
  0x09: 'NMEA',
  0x0a: 'ASP5033',
  0x0b: 'AUAV',
  0x0c: 'Scripting',
}

const TABLES: Record<SensorClass, Record<number, string>> = {
  imu: IMU,
  compass: COMPASS,
  baro: BARO,
  airspeed: AIRSPEED,
}

/** The largest ID the 24-bit layout can hold. */
const MAX_DEVICE_ID = 0xff_ffff

/**
 * Decodes a device ID parameter value. `null` for 0 (no sensor), for a value
 * that is not a whole number in the 24-bit range, or for an unknown value.
 */
export function decodeDeviceId(raw: number | null, kind: SensorClass): DeviceId | null {
  if (raw === null || !Number.isInteger(raw) || raw <= 0 || raw > MAX_DEVICE_ID) return null
  const busType = BUS_TYPES[raw & 0x07] ?? 'unknown'
  const bus = (raw >> 3) & 0x1f
  const address = (raw >> 8) & 0xff
  const devtype = (raw >> 16) & 0xff
  const device = busType === 'dronecan' ? null : (TABLES[kind][devtype] ?? null)
  return { raw, busType, bus, address, devtype, device }
}
