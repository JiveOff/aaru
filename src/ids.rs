//! TOML tables keyed by a number: the format only knows text keys.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, de};

pub fn by_id<'de, D, T>(deserializer: D) -> Result<HashMap<u64, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let table = HashMap::<String, T>::deserialize(deserializer)?;
    table
        .into_iter()
        .map(|(id, value)| match id.parse() {
            Ok(id) => Ok((id, value)),
            Err(_) => Err(de::Error::custom(format!("{id:?} is not an ID"))),
        })
        .collect()
}
