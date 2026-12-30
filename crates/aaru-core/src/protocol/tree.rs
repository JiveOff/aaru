//! Schemaless protobuf reading, field by field, keeping the groups.
//!
//! `proto` flattens everything, which is enough to look for a number. Here we
//! know which submessage each value belongs to.

use crate::protocol::proto::read_varint;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Varint(u64),
    Fixed32([u8; 4]),
    Fixed64([u8; 8]),
    Bytes(&'a [u8]),
}

/// Valid protobuf message. Copying only copies a reference.
#[derive(Clone, Copy, Debug)]
pub struct Message<'a>(&'a [u8]);

impl<'a> Message<'a> {
    /// `None` if the bytes are not a valid message.
    pub fn new(bytes: &'a [u8]) -> Option<Self> {
        let mut rest = bytes;
        while !rest.is_empty() {
            next(&mut rest)?;
        }
        Some(Self(bytes))
    }

    pub fn bytes(self) -> &'a [u8] {
        self.0
    }

    pub fn fields(self) -> impl Iterator<Item = (u32, Value<'a>)> {
        let mut rest = self.0;
        std::iter::from_fn(move || (!rest.is_empty()).then(|| next(&mut rest)).flatten())
    }

    pub fn int(self, field: u32) -> Option<u64> {
        self.fields().find_map(|(f, v)| match v {
            Value::Varint(v) if f == field => Some(v),
            _ => None,
        })
    }

    pub fn float(self, field: u32) -> Option<f32> {
        self.fields().find_map(|(f, v)| match v {
            Value::Fixed32(v) if f == field => Some(f32::from_le_bytes(v)),
            _ => None,
        })
    }

    /// List of numbers, packed or not.
    pub fn ints(self, field: u32) -> Vec<u64> {
        let mut out = Vec::new();
        for (_, value) in self.fields().filter(|(f, _)| *f == field) {
            match value {
                Value::Varint(value) => out.push(value),
                Value::Bytes(mut bytes) => {
                    while let Some(value) = read_varint(&mut bytes) {
                        out.push(value);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// All submessages of a repeated field.
    pub fn messages(self, field: u32) -> impl Iterator<Item = Message<'a>> {
        self.fields().filter_map(move |(f, v)| match v {
            Value::Bytes(b) if f == field => Message::new(b),
            _ => None,
        })
    }

    pub fn message(self, field: u32) -> Option<Message<'a>> {
        self.messages(field).next()
    }
}

fn next<'a>(bytes: &mut &'a [u8]) -> Option<(u32, Value<'a>)> {
    let tag = read_varint(bytes)?;
    let field = u32::try_from(tag >> 3).ok().filter(|f| *f != 0)?;
    let value = match tag & 7 {
        0 => Value::Varint(read_varint(bytes)?),
        1 => Value::Fixed64(take::<8>(bytes)?),
        2 => {
            let len = usize::try_from(read_varint(bytes)?).ok()?;
            let (content, rest) = bytes.split_at_checked(len)?;
            *bytes = rest;
            Value::Bytes(content)
        }
        5 => Value::Fixed32(take::<4>(bytes)?),
        _ => return None,
    };
    Some((field, value))
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = bytes.split_first_chunk::<N>()?;
    *bytes = rest;
    Some(*head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_repeated_groups_apart() {
        // 10: { 1: 5, 2: 7 }, 10: { 1: 6 }
        let bytes = [0x52, 4, 0x08, 5, 0x10, 7, 0x52, 2, 0x08, 6];
        let message = Message::new(&bytes).unwrap();
        let groups: Vec<_> = message.messages(10).map(|m| (m.int(1), m.int(2))).collect();
        assert_eq!(groups, [(Some(5), Some(7)), (Some(6), None)]);
    }

    #[test]
    fn reads_packed_and_plain_lists() {
        let bytes = [0x52, 3, 5, 0x96, 0x01, 0x50, 7];
        assert_eq!(Message::new(&bytes).unwrap().ints(10), [5, 150, 7]);
    }

    #[test]
    fn rejects_truncated_messages() {
        assert!(Message::new(&[0x52, 4, 0x08]).is_none());
        assert!(Message::new(&[0x0d, 1, 2]).is_none());
    }
}
