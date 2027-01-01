//! The WebSocket's messages in Protocol Buffers, made from the JSON ones by
//! following `docs/aaru.proto`: there is nothing else to keep up to date.

use std::sync::LazyLock;

use anyhow::{Context, Result};
use prost_reflect::prost::Message as _;
use prost_reflect::{
    DescriptorPool, DeserializeOptions, DynamicMessage, MessageDescriptor, SerializeOptions, Value,
};
use serde_json::Value as Json;

static MESSAGE: LazyLock<MessageDescriptor> = LazyLock::new(|| {
    let schema = include_bytes!(concat!(env!("OUT_DIR"), "/aaru.protoset"));
    let schema = DescriptorPool::decode(schema.as_slice()).expect("made by build.rs");
    schema.get_message_by_name("aaru.Message").expect("in it")
});

/// With `strict`, a field that the schema does not have is an error.
pub fn encode(message: &str, strict: bool) -> Result<Vec<u8>> {
    let mut json: Json = serde_json::from_str(message)?;
    let fields = json.as_object_mut().context("not an object")?;
    let kind = fields.remove("type").context("no type")?;
    let kind = kind.as_str().context("the type is not a text")?;
    let field = MESSAGE.get_field_by_name(kind).context("unknown type")?;
    let body = field.kind();
    let body = body.as_message().context("not a message")?.clone();
    let options = DeserializeOptions::new().deny_unknown_fields(strict);
    let body = DynamicMessage::deserialize_with_options(body, json, &options)?;
    let mut message = DynamicMessage::new(MESSAGE.clone());
    message.set_field(&field, Value::Message(body));
    Ok(message.encode_to_vec())
}

/// Back to JSON, without the fields that are unknown.
pub fn decode(message: &[u8]) -> Result<Json> {
    let message = DynamicMessage::decode(MESSAGE.clone(), message)?;
    let (field, body) = message.fields().next().context("empty message")?;
    let options = SerializeOptions::new()
        .use_proto_field_name(true)
        .stringify_64_bit_integers(false)
        .skip_default_fields(false);
    let body = body.as_message().context("not a message")?;
    let mut json = body.serialize_with_options(serde_json::value::Serializer, &options)?;
    without_absent(&mut json);
    json["type"] = field.name().into();
    Ok(json)
}

/// A map cannot be absent in Protocol Buffers: an empty one stands for none. Neither can a
/// list, but only these are not in every message of their kind.
fn without_absent(json: &mut Json) {
    match json {
        Json::Object(fields) => {
            fields.retain(|name, value| match value {
                Json::Object(map) => !map.is_empty(),
                Json::Array(items) => {
                    !items.is_empty()
                        || !["stats", "attacks", "elements", "reactions", "at", "impact"]
                            .contains(&&**name)
                }
                _ => true,
            });
            fields.values_mut().for_each(without_absent);
        }
        Json::Array(items) => items.iter_mut().for_each(without_absent),
        _ => {}
    }
}
