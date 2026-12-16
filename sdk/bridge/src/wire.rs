//! Foxglove's WebSocket protocol, version 1 (`foxglove.websocket.v1`,
//! https://github.com/foxglove/ws-protocol/blob/main/docs/spec.md), as far as
//! the bridge speaks it: JSON text messages for the protocol's own ops, and
//! little-endian binary messages for data and service calls.
//!
//! Server to client: `serverInfo`, `status`, `advertise`, `unadvertise`,
//! `advertiseServices`, `serviceCallFailure` (text); Message Data (`0x01`) and
//! Service Call Response (`0x03`) (binary). Client to server: `subscribe`,
//! `unsubscribe`, `advertise`, `unadvertise` (text); Client Message Data
//! (`0x01`) and Service Call Request (`0x02`) (binary). Parameters, time,
//! the connection graph and assets are not offered (`capabilities`).
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// The subprotocol a client asks for, and the server says back.
pub const SUBPROTOCOL: &str = "foxglove.websocket.v1";
/// The one message encoding the bridge takes and gives.
pub const JSON: &str = "json";
/// What every schema is written in.
pub const JSON_SCHEMA: &str = "jsonschema";
/// Any JSON object: the schema of a channel or service whose shape the
/// bridge does not know. Foxglove requires a JSON schema's root to say
/// `"type": "object"`.
pub const ANY_OBJECT: &str = r#"{"type":"object"}"#;
/// The server's capabilities: a client may publish, and call services.
pub const CAPABILITIES: [&str; 2] = ["clientPublish", "services"];

/// `status` levels.
pub const WARNING: u8 = 1;
pub const ERROR: u8 = 2;

/// Binary opcodes, server to client.
const MESSAGE_DATA: u8 = 0x01;
const SERVICE_CALL_RESPONSE: u8 = 0x03;
/// Binary opcodes, client to server.
const CLIENT_MESSAGE_DATA: u8 = 0x01;
const SERVICE_CALL_REQUEST: u8 = 0x02;

/// One channel as `advertise` tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advertised<'a> {
    pub id: u32,
    pub topic: &'a str,
    pub schema_name: &'a str,
    pub schema: &'a str,
    /// `latest`, `event` or `unknown`: the bus declaration's kind, an extra
    /// field a Foxglove client ignores.
    pub kind: &'a str,
}

/// One service as `advertiseServices` tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferedService<'a> {
    pub id: u32,
    pub name: &'a str,
}

/// `serverInfo`, its `metadata` the bus's root and `versions`
/// (`crate::version`), every value a string as Foxglove's metadata is.
pub fn server_info(session: &str, bus_root: &str, versions: Map<String, Value>) -> Value {
    let mut metadata = versions;
    metadata.insert("bus_root".into(), bus_root.into());
    json!({
        "op": "serverInfo",
        "name": pai_bus::compat::LEGACY_BRIDGE,
        "capabilities": CAPABILITIES,
        "supportedEncodings": [JSON],
        "metadata": metadata,
        "sessionId": session,
    })
}

pub fn advertise(channels: &[Advertised<'_>], robot: bool) -> Value {
    let channels: Vec<Value> = channels
        .iter()
        .map(|channel| {
            json!({
                "id": channel.id,
                "topic": pai_bus::compat::topic_for(channel.topic, robot),
                "encoding": JSON,
                "schemaName": pai_bus::compat::schema_for(channel.schema_name, robot),
                "schemaEncoding": JSON_SCHEMA,
                "schema": channel.schema,
                "lamp_kind": channel.kind,
            })
        })
        .collect();
    json!({"op": "advertise", "channels": channels})
}

pub fn unadvertise(ids: &[u32]) -> Value {
    json!({"op": "unadvertise", "channelIds": ids})
}

/// The services, each with any JSON object both ways. Both the
/// current `request`/`response` objects and the older `requestSchema` /
/// `responseSchema` strings are given, so a client of either age reads it.
pub fn advertise_services(services: &[OfferedService<'_>]) -> Value {
    let schema = |name: &str, part: &str| {
        json!({
            "encoding": JSON,
            "schemaName": format!("{name}/{part}"),
            "schemaEncoding": JSON_SCHEMA,
            "schema": ANY_OBJECT,
        })
    };
    let services: Vec<Value> = services
        .iter()
        .map(|service| {
            json!({
                "id": service.id,
                "name": service.name,
                "type": service.name,
                "request": schema(service.name, "Request"),
                "response": schema(service.name, "Response"),
                "requestSchema": ANY_OBJECT,
                "responseSchema": ANY_OBJECT,
            })
        })
        .collect();
    json!({"op": "advertiseServices", "services": services})
}

pub fn status(level: u8, message: &str) -> Value {
    json!({"op": "status", "level": level, "message": message})
}

pub fn service_call_failure(service: u32, call: u32, message: &str) -> Value {
    json!({"op": "serviceCallFailure", "serviceId": service, "callId": call, "message": message})
}

/// Message Data: one message of a client's subscription, `at_ns` its time
/// in nanoseconds since 1970.
pub fn message_data(subscription: u32, at_ns: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(13 + payload.len());
    out.push(MESSAGE_DATA);
    out.extend_from_slice(&subscription.to_le_bytes());
    out.extend_from_slice(&at_ns.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Service Call Response, always JSON.
pub fn service_call_response(service: u32, call: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(13 + JSON.len() + payload.len());
    out.push(SERVICE_CALL_RESPONSE);
    out.extend_from_slice(&service.to_le_bytes());
    out.extend_from_slice(&call.to_le_bytes());
    out.extend_from_slice(&(JSON.len() as u32).to_le_bytes());
    out.extend_from_slice(JSON.as_bytes());
    out.extend_from_slice(payload);
    out
}

/// A binary message from a client.
#[derive(Debug, PartialEq, Eq)]
pub enum Binary<'a> {
    /// Client Message Data: a message on a channel the client advertised.
    Publish { channel: u32, payload: &'a [u8] },
    /// Service Call Request.
    Call {
        service: u32,
        call: u32,
        encoding: &'a str,
        payload: &'a [u8],
    },
}

pub fn binary(data: &[u8]) -> Result<Binary<'_>, String> {
    let Some((&op, rest)) = data.split_first() else {
        return Err("an empty binary message".into());
    };
    match op {
        CLIENT_MESSAGE_DATA => {
            let (channel, payload) = u32_at(rest)?;
            Ok(Binary::Publish { channel, payload })
        }
        SERVICE_CALL_REQUEST => {
            let (service, rest) = u32_at(rest)?;
            let (call, rest) = u32_at(rest)?;
            let (length, rest) = u32_at(rest)?;
            let length = usize::try_from(length).unwrap_or(usize::MAX);
            if rest.len() < length {
                return Err("a service call cut short in its encoding".into());
            }
            let (encoding, payload) = rest.split_at(length);
            let encoding = std::str::from_utf8(encoding)
                .map_err(|_| "a service call's encoding is not UTF-8".to_owned())?;
            Ok(Binary::Call {
                service,
                call,
                encoding,
                payload,
            })
        }
        other => Err(format!("binary opcode {other} is not one a client sends")),
    }
}

fn u32_at(bytes: &[u8]) -> Result<(u32, &[u8]), String> {
    let Some((head, rest)) = bytes.split_first_chunk::<4>() else {
        return Err("a binary message cut short".into());
    };
    Ok((u32::from_le_bytes(*head), rest))
}

/// A channel a client advertises, to publish on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ClientChannel {
    pub id: u32,
    pub topic: String,
    pub encoding: String,
    /// `latest` for a topic that keeps its newest value for a new listener,
    /// `event` for one that doesn't; unsaid, as the bus declares it (else
    /// `event`). An extra field, as `advertise`'s `lamp_kind` is.
    #[serde(default)]
    pub lamp_kind: Option<String>,
}

/// A text message from a client.
#[derive(Debug, PartialEq, Eq)]
pub enum ClientOp {
    /// Each subscription's id, chosen by the client, and its channel's id.
    Subscribe(Vec<(u32, u32)>),
    Unsubscribe(Vec<u32>),
    Advertise(Vec<ClientChannel>),
    Unadvertise(Vec<u32>),
    /// An op of the protocol the bridge does not serve, by name.
    Other(String),
}

#[derive(Deserialize)]
struct Subscription {
    id: u32,
    #[serde(rename = "channelId")]
    channel_id: u32,
}

#[derive(Deserialize)]
struct Subscribe {
    subscriptions: Vec<Subscription>,
}

#[derive(Deserialize)]
struct Unsubscribe {
    #[serde(rename = "subscriptionIds")]
    subscription_ids: Vec<u32>,
}

#[derive(Deserialize)]
struct Advertise {
    channels: Vec<ClientChannel>,
}

#[derive(Deserialize)]
struct Unadvertise {
    #[serde(rename = "channelIds")]
    channel_ids: Vec<u32>,
}

pub fn client_op(text: &str) -> Result<ClientOp, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|_| "a text message that is not JSON".to_owned())?;
    let Some(op) = value.get("op").and_then(Value::as_str).map(str::to_owned) else {
        return Err("a text message with no op".into());
    };
    let shape = |error: serde_json::Error| format!("{op}: {error}");
    Ok(match op.as_str() {
        "subscribe" => ClientOp::Subscribe(
            serde_json::from_value::<Subscribe>(value)
                .map_err(shape)?
                .subscriptions
                .into_iter()
                .map(|subscription| (subscription.id, subscription.channel_id))
                .collect(),
        ),
        "unsubscribe" => ClientOp::Unsubscribe(
            serde_json::from_value::<Unsubscribe>(value)
                .map_err(shape)?
                .subscription_ids,
        ),
        "advertise" => ClientOp::Advertise(
            serde_json::from_value::<Advertise>(value)
                .map_err(shape)?
                .channels,
        ),
        "unadvertise" => ClientOp::Unadvertise(
            serde_json::from_value::<Unadvertise>(value)
                .map_err(shape)?
                .channel_ids,
        ),
        _ => ClientOp::Other(op),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_data_is_its_opcode_subscription_time_and_payload_little_endian() {
        let data = message_data(0x0102_0304, 0x1122_3344_5566_7788, b"{}");
        assert_eq!(
            data,
            [
                1, 4, 3, 2, 1, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, b'{', b'}'
            ]
        );
    }

    #[test]
    fn a_service_call_reads_back_and_its_response_names_json() {
        let mut request = vec![2];
        request.extend_from_slice(&7u32.to_le_bytes());
        request.extend_from_slice(&9u32.to_le_bytes());
        request.extend_from_slice(&4u32.to_le_bytes());
        request.extend_from_slice(b"json{\"a\":1}");
        assert_eq!(
            binary(&request),
            Ok(Binary::Call {
                service: 7,
                call: 9,
                encoding: "json",
                payload: b"{\"a\":1}",
            })
        );
        let response = service_call_response(7, 9, b"{}");
        assert_eq!(response[0], 3);
        assert_eq!(&response[1..5], &7u32.to_le_bytes());
        assert_eq!(&response[5..9], &9u32.to_le_bytes());
        assert_eq!(&response[9..13], &4u32.to_le_bytes());
        assert_eq!(&response[13..], b"json{}");
        // Cut short anywhere: refused, never read past the end.
        for end in 0..request.len() - 7 {
            assert!(binary(&request[..end]).is_err(), "{end}");
        }
        assert_eq!(
            binary(&[1, 5, 0, 0, 0, b'x']),
            Ok(Binary::Publish {
                channel: 5,
                payload: b"x"
            })
        );
        assert!(binary(&[9]).is_err());
    }

    #[test]
    fn every_service_schema_is_an_object_at_its_root_as_foxglove_requires() {
        let told = advertise_services(&[OfferedService {
            id: 1,
            name: "voice/say",
        }]);
        let service = &told["services"][0];
        for schema in [
            &service["request"]["schema"],
            &service["response"]["schema"],
            &service["requestSchema"],
            &service["responseSchema"],
        ] {
            let read: Value = serde_json::from_str(schema.as_str().unwrap()).unwrap();
            assert_eq!(read["type"], "object");
        }
    }

    #[test]
    fn the_client_ops_read_as_foxglove_writes_them() {
        assert_eq!(
            client_op(r#"{"op":"subscribe","subscriptions":[{"id":1,"channelId":4}]}"#),
            Ok(ClientOp::Subscribe(vec![(1, 4)]))
        );
        assert_eq!(
            client_op(r#"{"op":"unsubscribe","subscriptionIds":[1,2]}"#),
            Ok(ClientOp::Unsubscribe(vec![1, 2]))
        );
        assert_eq!(
            client_op(
                r#"{"op":"advertise","channels":[{"id":3,"topic":"my/topic","encoding":"json","schemaName":"x"}]}"#
            ),
            Ok(ClientOp::Advertise(vec![ClientChannel {
                id: 3,
                topic: "my/topic".into(),
                encoding: "json".into(),
                lamp_kind: None,
            }]))
        );
        assert_eq!(
            client_op(r#"{"op":"unadvertise","channelIds":[3]}"#),
            Ok(ClientOp::Unadvertise(vec![3]))
        );
        assert_eq!(
            client_op(r#"{"op":"getParameters","parameterNames":[]}"#),
            Ok(ClientOp::Other("getParameters".into()))
        );
        assert!(client_op("nope").is_err());
        assert!(client_op(r#"{"op":"subscribe"}"#).is_err());
    }
}
