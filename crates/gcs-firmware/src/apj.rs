//! `.apj` firmware files: JSON with the image(s) zlib-compressed and in
//! base64 (`Tools/ardupilotwaf/chibios.py`, `generate_apj`).
//!
//! ArduPilot publishes no checksum for them. What a file can prove about
//! itself is checked here: its marker, that the image unpacks (zlib carries
//! an Adler-32 of the content) and that it is as long as the file says.

use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use gcs_types::ApjProblem;
use serde_json::{Map, Value};

const MAGIC: &str = "APJFWv1";
/// More than any flash a board has, external chips included.
const MAX_IMAGE_BYTES: u32 = 64 * 1024 * 1024;
/// The bootloader takes whole 32-bit words.
const WORD: usize = 4;

/// An unpacked firmware file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Apj {
    pub board_id: u32,
    /// The board's name (`summary`), if the file has one.
    pub board_name: Option<String>,
    /// The commit it was built from (`git_identity`), if the file says.
    pub git_sha: Option<String>,
    /// For the board's own flash, padded to whole words. Empty on boards that
    /// run from external flash.
    pub image: Vec<u8>,
    /// For the external flash chip, padded to whole words. Mostly empty.
    pub ext_image: Vec<u8>,
    /// Sizes as in the file, without padding.
    pub image_bytes: u32,
    pub ext_image_bytes: u32,
}

impl Apj {
    pub fn parse(bytes: &[u8]) -> Result<Self, ApjProblem> {
        let json: Value = serde_json::from_slice(bytes).map_err(|_| ApjProblem::NotApj)?;
        let fields = json.as_object().ok_or(ApjProblem::NotApj)?;
        if fields.get("magic").and_then(Value::as_str) != Some(MAGIC) {
            return Err(ApjProblem::NotApj);
        }
        let board_id = number(fields, "board_id")?;
        let image_bytes = number(fields, "image_size")?;
        let image = unpack(fields, "image", image_bytes)?;
        // Files from before external flash support have neither field.
        let ext_image_bytes = match fields.get("extf_image_size") {
            None => 0,
            Some(_) => number(fields, "extf_image_size")?,
        };
        let ext_image = if ext_image_bytes == 0 {
            Vec::new()
        } else {
            unpack(fields, "extf_image", ext_image_bytes)?
        };
        if image.is_empty() && ext_image.is_empty() {
            return Err(ApjProblem::Empty);
        }
        Ok(Self {
            board_id,
            board_name: text(fields, "summary"),
            git_sha: text(fields, "git_identity"),
            image,
            ext_image,
            image_bytes,
            ext_image_bytes,
        })
    }
}

fn field(name: &str) -> ApjProblem {
    ApjProblem::Field {
        name: name.to_owned(),
    }
}

fn number(fields: &Map<String, Value>, name: &str) -> Result<u32, ApjProblem> {
    fields
        .get(name)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| field(name))
}

fn text(fields: &Map<String, Value>, name: &str) -> Option<String> {
    let text = fields.get(name)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Unpacks an image that must be `stated` bytes long, and pads it with
/// erased bytes to whole words.
fn unpack(fields: &Map<String, Value>, name: &str, stated: u32) -> Result<Vec<u8>, ApjProblem> {
    let packed = fields
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| field(name))?;
    if stated > MAX_IMAGE_BYTES {
        return Err(field("image_size"));
    }
    let packed = STANDARD.decode(packed).map_err(|_| ApjProblem::Damaged)?;
    let mut image = Vec::with_capacity(stated as usize + WORD);
    // One byte more than stated is enough to see that it is too long.
    flate2::read::ZlibDecoder::new(&packed[..])
        .take(u64::from(stated) + 1)
        .read_to_end(&mut image)
        .map_err(|_| ApjProblem::Damaged)?;
    if image.len() != stated as usize {
        return Err(ApjProblem::Size);
    }
    image.resize(image.len().next_multiple_of(WORD), 0xFF);
    Ok(image)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    use serde_json::json;

    use super::*;

    pub(crate) fn packed(image: &[u8]) -> String {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(image).unwrap();
        STANDARD.encode(z.finish().unwrap())
    }

    fn file(image: &[u8]) -> Value {
        json!({
            "magic": MAGIC, "board_id": 1063, "summary": "CubeOrangePlus", "git_identity": "d9c5097c",
            "image": packed(image), "image_size": image.len(),
        })
    }

    fn parse(value: &Value) -> Result<Apj, ApjProblem> {
        Apj::parse(value.to_string().as_bytes())
    }

    #[test]
    fn unpacks_and_pads_to_words() {
        let apj = parse(&file(&[1, 2, 3, 4, 5])).unwrap();
        assert_eq!(apj.image, [1, 2, 3, 4, 5, 0xFF, 0xFF, 0xFF]);
        assert_eq!((apj.image_bytes, apj.board_id), (5, 1063));
        assert_eq!(apj.board_name.as_deref(), Some("CubeOrangePlus"));
        assert_eq!(apj.git_sha.as_deref(), Some("d9c5097c"));
        assert!(apj.ext_image.is_empty());
    }

    #[test]
    fn takes_a_board_that_runs_from_external_flash() {
        let mut value = file(&[]);
        value["extf_image"] = packed(&[7; 8]).into();
        value["extf_image_size"] = 8.into();
        let apj = parse(&value).unwrap();
        assert!(apj.image.is_empty());
        assert_eq!(apj.ext_image, [7; 8]);
    }

    #[test]
    fn refuses_what_is_not_an_apj() {
        assert_eq!(Apj::parse(b"\x7fELF"), Err(ApjProblem::NotApj));
        assert_eq!(Apj::parse(b"[]"), Err(ApjProblem::NotApj));
        let mut value = file(&[1; 4]);
        value["magic"] = "PX4FWv1".into();
        assert_eq!(parse(&value), Err(ApjProblem::NotApj));
    }

    #[test]
    fn refuses_missing_and_wrong_fields() {
        for name in ["board_id", "image_size", "image"] {
            let mut value = file(&[1; 4]);
            value.as_object_mut().unwrap().remove(name);
            assert_eq!(parse(&value), Err(field(name)));
        }
        let mut value = file(&[1; 4]);
        value["board_id"] = (-1).into();
        assert_eq!(parse(&value), Err(field("board_id")));
    }

    #[test]
    fn refuses_a_damaged_image() {
        let mut value = file(&[1; 400]);
        let mut packed = STANDARD.decode(value["image"].as_str().unwrap()).unwrap();
        let last = packed.len() - 1;
        packed[last] ^= 1; // the Adler-32 at the end
        value["image"] = STANDARD.encode(&packed).into();
        assert_eq!(parse(&value), Err(ApjProblem::Damaged));
        value["image"] = "%%%".into();
        assert_eq!(parse(&value), Err(ApjProblem::Damaged));
    }

    #[test]
    fn refuses_another_length_than_stated() {
        let mut value = file(&[1; 8]);
        value["image_size"] = 12.into();
        assert_eq!(parse(&value), Err(ApjProblem::Size));
        // Too long: unpacking stops one byte after.
        value["image_size"] = 4.into();
        assert_eq!(parse(&value), Err(ApjProblem::Size));
        assert_eq!(parse(&file(&[])), Err(ApjProblem::Empty));
    }
}
