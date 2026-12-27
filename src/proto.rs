//! Décodage protobuf sans schéma : on n'extrait que les nombres.

/// Entier trouvé dans un message, avec son chemin de champs (`[3, 1]` = champ 1
/// du sous-message 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Varint {
    pub path: Vec<u32>,
    pub value: u64,
}

/// Champ de 32 bits lu comme un flottant.
#[derive(Clone, Debug, PartialEq)]
pub struct Float {
    pub path: Vec<u32>,
    pub value: f32,
}

#[derive(Default)]
pub struct Numbers {
    pub varints: Vec<Varint>,
    pub floats: Vec<Float>,
}

const MAX_DEPTH: usize = 8;

/// `None` si les octets ne forment pas un message protobuf valide.
pub fn numbers(bytes: &[u8]) -> Option<Numbers> {
    let mut out = Numbers::default();
    walk(bytes, &mut Vec::new(), &mut out)?;
    Some(out)
}

pub fn varints(bytes: &[u8]) -> Option<Vec<Varint>> {
    numbers(bytes).map(|n| n.varints)
}

fn walk(mut bytes: &[u8], path: &mut Vec<u32>, out: &mut Numbers) -> Option<()> {
    while !bytes.is_empty() {
        let tag = read_varint(&mut bytes)?;
        let field = u32::try_from(tag >> 3).ok().filter(|f| *f != 0)?;
        path.push(field);
        match tag & 7 {
            0 => {
                let value = read_varint(&mut bytes)?;
                out.varints.push(Varint {
                    path: path.clone(),
                    value,
                });
            }
            1 => bytes = bytes.get(8..)?,
            2 => {
                let len = usize::try_from(read_varint(&mut bytes)?).ok()?;
                let content = bytes.get(..len)?;
                bytes = &bytes[len..];
                // Sous-message, texte ou octets : rien ne le dit, donc on essaie
                // et on oublie le résultat si ça ne se décode pas.
                let kept = (out.varints.len(), out.floats.len());
                let depth = path.len();
                if depth < MAX_DEPTH && walk(content, path, out).is_none() {
                    out.varints.truncate(kept.0);
                    out.floats.truncate(kept.1);
                    path.truncate(depth);
                }
            }
            5 => {
                let (value, rest) = bytes.split_first_chunk::<4>()?;
                bytes = rest;
                out.floats.push(Float {
                    path: path.clone(),
                    value: f32::from_le_bytes(*value),
                });
            }
            _ => return None,
        }
        path.pop();
    }
    Some(())
}

pub(crate) fn read_varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for i in 0..10 {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(bytes: &[u8]) -> Option<Vec<(Vec<u32>, u64)>> {
        varints(bytes).map(|v| v.into_iter().map(|v| (v.path, v.value)).collect())
    }

    #[test]
    fn reads_nested_and_multibyte_varints() {
        // 1: 300, 3: { 2: 7 }, 4: 1
        let bytes = [0x08, 0xac, 0x02, 0x1a, 0x02, 0x10, 0x07, 0x20, 0x01];
        let expected = vec![(vec![1], 300), (vec![3, 2], 7), (vec![4], 1)];
        assert_eq!(flat(&bytes), Some(expected));
    }

    #[test]
    fn skips_text_and_keeps_following_fields() {
        // 1: "\xff\xff" (indécodable), 2: 5
        assert_eq!(
            flat(&[0x0a, 0x02, 0xff, 0xff, 0x10, 0x05]),
            Some(vec![(vec![2], 5)])
        );
    }

    #[test]
    fn reads_nested_floats() {
        // 2: { 1: 1234.5 }
        let mut bytes = vec![0x12, 0x05, 0x0d];
        bytes.extend(1234.5f32.to_le_bytes());
        let floats = numbers(&bytes).unwrap().floats;
        let expected = Float {
            path: vec![2, 1],
            value: 1234.5,
        };
        assert_eq!(floats, [expected]);
    }

    #[test]
    fn rejects_truncated_messages() {
        assert_eq!(flat(&[0x08]), None);
        assert_eq!(flat(&[0x0a, 0x05, 0x01]), None);
    }
}
