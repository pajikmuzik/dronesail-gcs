//! The fields of any MAVLink message, by name, for the inspector.
//!
//! The `mavlink` crate has no field tables, but its generated types
//! implement `Serialize`. This is a small serializer that keeps apart what
//! JSON would mix up:
//!
//! * an enum serializes as a struct with one `type` entry holding its name;
//! * a bitmask writes its flag names with `collect_str` for people and its
//!   number otherwise (`bitflags`), while real text uses `serialize_str`. So
//!   the message is read twice, once for the names and once for the numbers;
//! * 64-bit integers and NaN, which JSON numbers cannot carry.

use std::fmt::Display;

use gcs_proto::dialect::MavMessage;
use gcs_types::{FieldValue, MessageField};
use serde::ser::{self, Impossible, Serialize};

/// The fields in MAVLink's wire order, or `None` if the message cannot be
/// read this way.
pub fn fields(message: &MavMessage) -> Option<Vec<MessageField>> {
    let names = read(message, true)?;
    let numbers = read(message, false)?;
    let fields = names
        .into_iter()
        .zip(numbers)
        .map(|((name, value), (_, number))| {
            let value = match value {
                Raw::Number(text) => FieldValue::Number { text },
                Raw::Text(text) => FieldValue::Text { text },
                Raw::Enum(name) => FieldValue::Enum { name },
                Raw::Flags(names) => FieldValue::Flags {
                    hex: match number {
                        Raw::Number(n) => n.parse().map_or(n, |bits: u64| format!("0x{bits:X}")),
                        _ => String::new(),
                    },
                    names: names
                        .split('|')
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .collect(),
                },
                Raw::List(items) => FieldValue::List { items },
                Raw::Unreadable => FieldValue::Unreadable,
            };
            MessageField { name, value }
        })
        .collect();
    Some(fields)
}

/// The enum name of one field, e.g. `mavtype` of a heartbeat.
pub fn enum_name(fields: &[MessageField], field: &str) -> Option<String> {
    fields
        .iter()
        .find(|f| f.name == field)
        .and_then(|f| match &f.value {
            FieldValue::Enum { name } => Some(name.clone()),
            _ => None,
        })
}

fn read(message: &MavMessage, for_people: bool) -> Option<Vec<(String, Raw)>> {
    let mut fields = Fields {
        for_people,
        fields: Vec::new(),
    };
    message.serialize(&mut fields).ok()?;
    // The message itself carries its name as its first `type` entry.
    if fields.fields.first().is_some_and(|(name, _)| name == TAG) {
        fields.fields.remove(0);
    }
    Some(fields.fields)
}

/// Where serde puts the variant name of the crate's enums and messages.
const TAG: &str = "type";

#[derive(Debug, Clone, PartialEq)]
enum Raw {
    Number(String),
    Text(String),
    Enum(String),
    Flags(String),
    List(Vec<String>),
    /// Text that is not UTF-8, e.g. a chunk that cuts a character in two.
    Unreadable,
}

impl Raw {
    fn into_text(self) -> String {
        match self {
            Self::Number(s) | Self::Text(s) | Self::Enum(s) | Self::Flags(s) => s,
            Self::List(items) => items.join(", "),
            Self::Unreadable => String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum FieldError {
    #[error("{0}")]
    Custom(String),
    #[error("not a MAVLink field")]
    Unsupported,
}

impl ser::Error for FieldError {
    fn custom<T: Display>(msg: T) -> Self {
        Self::Custom(msg.to_string())
    }
}

/// Serializer for a whole message: a struct with its fields.
struct Fields {
    for_people: bool,
    fields: Vec<(String, Raw)>,
}

impl ser::SerializeStruct for &mut Fields {
    type Ok = ();
    type Error = FieldError;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), FieldError> {
        let for_people = self.for_people;
        // One bad field must not hide the others.
        let raw = value.serialize(Field { for_people }).unwrap_or(Raw::Unreadable);
        self.fields.push((key.to_owned(), raw));
        Ok(())
    }
    fn end(self) -> Result<(), FieldError> {
        Ok(())
    }
}

/// Serializer for one field.
#[derive(Clone, Copy)]
struct Field {
    for_people: bool,
}

/// Array elements.
struct List {
    field: Field,
    items: Vec<String>,
}

impl List {
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), FieldError> {
        self.items.push(value.serialize(self.field)?.into_text());
        Ok(())
    }
}
impl ser::SerializeSeq for List {
    type Ok = Raw;
    type Error = FieldError;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), FieldError> {
        self.push(value)
    }
    fn end(self) -> Result<Raw, FieldError> {
        Ok(Raw::List(self.items))
    }
}
impl ser::SerializeTuple for List {
    type Ok = Raw;
    type Error = FieldError;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), FieldError> {
        self.push(value)
    }
    fn end(self) -> Result<Raw, FieldError> {
        Ok(Raw::List(self.items))
    }
}

/// An enum: `{ type: NAME }`.
struct Tagged {
    field: Field,
    name: Option<String>,
}
impl ser::SerializeStruct for Tagged {
    type Ok = Raw;
    type Error = FieldError;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), FieldError> {
        if key != TAG {
            return Err(FieldError::Unsupported);
        }
        self.name = Some(value.serialize(self.field)?.into_text());
        Ok(())
    }
    fn end(self) -> Result<Raw, FieldError> {
        self.name.map(Raw::Enum).ok_or(FieldError::Unsupported)
    }
}

macro_rules! numbers {
    ($($method:ident: $type:ty),* $(,)?) => {
        $(fn $method(self, v: $type) -> Result<Raw, FieldError> {
            Ok(Raw::Number(v.to_string()))
        })*
    };
}
/// Methods no MAVLink field uses.
macro_rules! unsupported {
    ($ok:ty; $($method:ident($($arg:ty),*)),* $(,)?) => {
        $(fn $method(self, $(_: $arg),*) -> Result<$ok, FieldError> {
            Err(FieldError::Unsupported)
        })*
    };
}

impl ser::Serializer for Field {
    type Ok = Raw;
    type Error = FieldError;
    type SerializeSeq = List;
    type SerializeTuple = List;
    type SerializeTupleStruct = Impossible<Raw, FieldError>;
    type SerializeTupleVariant = Impossible<Raw, FieldError>;
    type SerializeMap = Impossible<Raw, FieldError>;
    type SerializeStruct = Tagged;
    type SerializeStructVariant = Impossible<Raw, FieldError>;

    numbers! {
        serialize_i8: i8, serialize_i16: i16, serialize_i32: i32, serialize_i64: i64,
        serialize_u8: u8, serialize_u16: u16, serialize_u32: u32, serialize_u64: u64,
        serialize_f32: f32, serialize_f64: f64,
    }
    unsupported! { Raw; serialize_bool(bool), serialize_char(char), serialize_bytes(&[u8]),
    serialize_none(), serialize_unit(), serialize_unit_struct(&'static str) }

    fn is_human_readable(&self) -> bool {
        self.for_people
    }
    fn serialize_str(self, v: &str) -> Result<Raw, FieldError> {
        Ok(Raw::Text(v.to_owned()))
    }
    fn collect_str<T: Display + ?Sized>(self, value: &T) -> Result<Raw, FieldError> {
        Ok(Raw::Flags(value.to_string()))
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Raw, FieldError> {
        value.serialize(self)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Raw, FieldError> {
        Ok(Raw::Enum(variant.to_owned()))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<Raw, FieldError> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<Raw, FieldError> {
        Err(FieldError::Unsupported)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<List, FieldError> {
        Ok(List {
            field: self,
            items: Vec::new(),
        })
    }
    fn serialize_tuple(self, _: usize) -> Result<List, FieldError> {
        self.serialize_seq(None)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Tagged, FieldError> {
        Ok(Tagged {
            field: self,
            name: None,
        })
    }
    unsupported! { Impossible<Raw, FieldError>;
    serialize_tuple_struct(&'static str, usize), serialize_map(Option<usize>),
    serialize_tuple_variant(&'static str, u32, &'static str, usize),
    serialize_struct_variant(&'static str, u32, &'static str, usize) }
}

impl<'a> ser::Serializer for &'a mut Fields {
    type Ok = ();
    type Error = FieldError;
    type SerializeSeq = Impossible<(), FieldError>;
    type SerializeTuple = Impossible<(), FieldError>;
    type SerializeTupleStruct = Impossible<(), FieldError>;
    type SerializeTupleVariant = Impossible<(), FieldError>;
    type SerializeMap = Impossible<(), FieldError>;
    type SerializeStruct = &'a mut Fields;
    type SerializeStructVariant = Impossible<(), FieldError>;

    fn is_human_readable(&self) -> bool {
        self.for_people
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, FieldError> {
        Ok(self)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), FieldError> {
        value.serialize(self)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), FieldError> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<(), FieldError> {
        value.serialize(self)
    }
    unsupported! { (); serialize_bool(bool), serialize_char(char), serialize_bytes(&[u8]),
    serialize_i8(i8), serialize_i16(i16), serialize_i32(i32), serialize_i64(i64),
    serialize_u8(u8), serialize_u16(u16), serialize_u32(u32), serialize_u64(u64),
    serialize_f32(f32), serialize_f64(f64), serialize_str(&str), serialize_none(),
    serialize_unit(), serialize_unit_struct(&'static str),
    serialize_unit_variant(&'static str, u32, &'static str) }
    unsupported! { Impossible<(), FieldError>;
    serialize_seq(Option<usize>), serialize_tuple(usize), serialize_map(Option<usize>),
    serialize_tuple_struct(&'static str, usize),
    serialize_tuple_variant(&'static str, u32, &'static str, usize),
    serialize_struct_variant(&'static str, u32, &'static str, usize) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gcs_proto::dialect::{
        ATTITUDE_DATA, AUTOPILOT_VERSION_DATA, BATTERY_STATUS_DATA, HEARTBEAT_DATA, MavModeFlag, MavState,
        MavType, PARAM_VALUE_DATA, STATUSTEXT_DATA,
    };
    use mavlink::Message;
    use mavlink::types::CharArray;

    fn value(message: &MavMessage, field: &str) -> FieldValue {
        fields(message)
            .expect("readable")
            .into_iter()
            .find(|f| f.name == field)
            .unwrap_or_else(|| panic!("no field {field}"))
            .value
    }
    fn number(text: &str) -> FieldValue {
        FieldValue::Number { text: text.into() }
    }

    #[test]
    fn tells_enums_flags_and_numbers_apart() {
        let heartbeat = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 5,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            base_mode: MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED
                | MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED,
            system_status: MavState::MAV_STATE_ACTIVE,
            ..Default::default()
        });
        let all = fields(&heartbeat).unwrap();
        assert!(all.iter().all(|f| f.name != TAG), "{all:?}");
        assert_eq!(all.len(), 6);
        assert_eq!(value(&heartbeat, "custom_mode"), number("5"));
        assert_eq!(enum_name(&all, "mavtype").as_deref(), Some("MAV_TYPE_QUADROTOR"));
        assert_eq!(
            value(&heartbeat, "base_mode"),
            FieldValue::Flags {
                hex: "0x81".into(),
                names: vec![
                    "MAV_MODE_FLAG_SAFETY_ARMED".into(),
                    "MAV_MODE_FLAG_CUSTOM_MODE_ENABLED".into()
                ],
            }
        );
    }

    #[test]
    fn no_flags_is_zero_and_empty() {
        let heartbeat = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            base_mode: MavModeFlag::empty(),
            ..Default::default()
        });
        let none = FieldValue::Flags {
            hex: "0x0".into(),
            names: vec![],
        };
        assert_eq!(value(&heartbeat, "base_mode"), none);
    }

    #[test]
    fn text_that_looks_like_a_flag_stays_text() {
        let param = MavMessage::PARAM_VALUE(PARAM_VALUE_DATA {
            param_id: CharArray::from("RC1_MIN"),
            ..Default::default()
        });
        let text = FieldValue::Text {
            text: "RC1_MIN".into(),
        };
        assert_eq!(value(&param, "param_id"), text);
    }

    #[test]
    fn text_that_is_not_utf8_does_not_hide_the_other_fields() {
        // "°" cut in two at the end of a chunk.
        let mut bytes = [0_u8; 50];
        bytes[..3].copy_from_slice(&[b'4', b'5', 0xC2]);
        let cut = MavMessage::STATUSTEXT(STATUSTEXT_DATA {
            text: CharArray::new(bytes),
            id: 7,
            ..Default::default()
        });
        assert_eq!(value(&cut, "text"), FieldValue::Unreadable);
        assert_eq!(value(&cut, "id"), number("7"));
    }

    #[test]
    fn keeps_nan_and_every_digit_of_64_bit_numbers() {
        let attitude = MavMessage::ATTITUDE(ATTITUDE_DATA {
            roll: f32::NAN,
            pitch: 0.1,
            ..Default::default()
        });
        assert_eq!(value(&attitude, "roll"), number("NaN"));
        assert_eq!(value(&attitude, "pitch"), number("0.1"));
        let version = MavMessage::AUTOPILOT_VERSION(AUTOPILOT_VERSION_DATA {
            uid: u64::MAX,
            ..Default::default()
        });
        assert_eq!(value(&version, "uid"), number("18446744073709551615"));
    }

    #[test]
    fn arrays_are_lists() {
        let battery = MavMessage::BATTERY_STATUS(BATTERY_STATUS_DATA {
            voltages: [4100, 4090, 0, 0, 0, 0, 0, 0, 0, u16::MAX],
            ..Default::default()
        });
        let FieldValue::List { items } = value(&battery, "voltages") else {
            panic!("not a list");
        };
        assert_eq!(
            (items.len(), items[0].as_str(), items[9].as_str()),
            (10, "4100", "65535")
        );
    }

    #[test]
    fn reads_every_message_of_the_dialect() {
        let mut read = 0;
        for id in 0..70_000 {
            let Some(message) = MavMessage::default_message_from_id(id) else {
                continue;
            };
            let read_well =
                fields(&message).is_some_and(|f| f.iter().all(|f| f.value != FieldValue::Unreadable));
            assert!(read_well, "{} ({id})", message.message_name());
            read += 1;
        }
        assert!(read > 250, "only {read} messages");
    }
}
