//! The CRC-32 the bootloader computes over its flash (`GET_CRC`).

const POLYNOMIAL: u32 = 0xEDB8_8320;

const TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut value = i as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                (value >> 1) ^ POLYNOMIAL
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    table
};

/// Feeds `bytes` into the checksum. Unlike the usual CRC-32, the bootloader
/// starts at 0 and does not invert the result (`crc32_small`).
pub fn crc32(state: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(state, |crc, byte| {
        TABLE[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8)
    })
}

/// The checksum of a flash of `flash_len` bytes that holds `image` and is
/// erased (0xFF) behind it.
pub fn crc_of_flash(image: &[u8], flash_len: usize) -> u32 {
    let erased = flash_len.saturating_sub(image.len());
    (0..erased).fold(crc32(0, image), |crc, _| crc32(crc, &[0xFF]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_the_common_crc32_but_for_start_and_end() {
        // The check value of CRC-32/ISO-HDLC.
        assert_eq!(crc32(u32::MAX, b"123456789") ^ u32::MAX, 0xCBF4_3926);
    }

    #[test]
    fn counts_the_erased_rest_of_the_flash() {
        assert_eq!(crc_of_flash(&[1, 2], 4), crc32(0, &[1, 2, 0xFF, 0xFF]));
        assert_eq!(crc_of_flash(&[1, 2], 2), crc32(0, &[1, 2]));
    }
}
