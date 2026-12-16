//! Bus calls share the sockets' single store owner. The service library checks
//! the datagram's unit and uid, deadline and call_id before delivery. Never
//! trust the source header or a field in the caller's JSON for authorization.
use super::{Memory, Server};
use crate::protocol;
use lamp_bus::{
    Bus,
    service::{self, Writer},
};
use serde_json::Value;
use std::{io, path::Path, time::Duration};

const VOICE: Writer = Writer::new("lamp-voice.service", "root");
const CLOUD: Writer = Writer::new("lamp-cloud.service", "lampos");
const CONTROL: Writer = Writer::new("lamp-control.service", "lampos");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Remember,
    Recall,
    Forget,
}

impl Operation {
    pub(super) fn descriptor(self) -> (&'static str, &'static str, &'static [Writer]) {
        match self {
            Self::Remember => ("memory/remember", "lamp_msgs/Remember", &[VOICE]),
            Self::Recall => ("memory/recall", "lamp_msgs/Recall", &[VOICE]),
            Self::Forget => (
                "memory/forget",
                "lamp_msgs/Forget",
                &[VOICE, CLOUD, CONTROL],
            ),
        }
    }

    // Select the operation *before* handing anything to the common decoder.
    // In particular a read cannot smuggle a write or bypass deduplication.
    pub(super) fn line(self, unit: Option<&str>, mut body: Value) -> Result<Vec<u8>, String> {
        let denied = || "not allowed".to_owned();
        let object = body.as_object_mut().ok_or_else(denied)?;
        let op = object.get("op").and_then(Value::as_str);
        match self {
            Self::Remember | Self::Recall if unit == Some(VOICE.unit) => {
                let expected = if self == Self::Remember {
                    "remember"
                } else {
                    "recall"
                };
                if object.contains_key("op") && op != Some(expected) {
                    return Err(denied());
                }
                object.insert("op".into(), expected.into());
            }
            Self::Forget if unit == Some(VOICE.unit) => {
                if !matches!(
                    op,
                    Some("forget" | "forget_last" | "forget_all" | "forget_person" | "forget_said")
                ) {
                    return Err(denied());
                }
            }
            Self::Forget
                if (unit == Some(CLOUD.unit) && op == Some("forget_person"))
                    || (unit == Some(CONTROL.unit)
                        && op == Some(lamp_msgs::app_fact::FORGET_OP)) =>
            {
                // The same strict shape and ID checks as forget.sock, with
                // each caller limited to its own operation.
                return protocol::narrow(body.to_string().as_bytes()).map_err(|_| denied());
            }
            _ => return Err(denied()),
        }
        Ok(body.to_string().into_bytes())
    }

    pub(super) fn result(self, line: &str) -> Result<Value, String> {
        let mut value: Value = serde_json::from_str(line).map_err(|_| "bad response")?;
        if value["ok"] != true {
            // Only a code may appear in the public completion receipt.
            return Err(value["error"].as_str().unwrap_or("failed").to_owned());
        }
        if self == Self::Forget {
            // The socket answer can also carry history continuation tokens.
            // Keep those and any future private fields off this public reply.
            value
                .as_object_mut()
                .ok_or("bad response")?
                .retain(|key, _| matches!(key.as_str(), "ok" | "removed" | "rules"));
        }
        Ok(value)
    }
}

impl Server {
    pub fn bind_services(&mut self, root: &Path) -> io::Result<()> {
        let bus = Bus::new(root)?;
        self.bind_with(|op| {
            let (name, ty, writers) = op.descriptor();
            if op == Operation::Forget {
                service::Server::bind(&bus, name, ty, "memory", writers)
            } else {
                service::Server::bind_private(&bus, name, ty, "memory", writers)
            }
        })
    }

    fn bind_with(
        &mut self,
        mut bind: impl FnMut(Operation) -> io::Result<service::Server>,
    ) -> io::Result<()> {
        let mut services = Vec::new();
        for op in [Operation::Remember, Operation::Recall, Operation::Forget] {
            services.push((op, bind(op)?));
        }
        self.listener.set_nonblocking(true)?;
        self.services = services;
        Ok(())
    }

    pub(super) fn clear_recalls(&mut self) {
        for (op, server) in &mut self.services {
            if *op == Operation::Recall {
                server.clear_replies();
            }
        }
    }

    pub(super) fn call(
        &mut self,
        index: usize,
        store: &mut (impl Memory + ?Sized),
        clock: &mut dyn FnMut() -> u64,
        log: &mut dyn FnMut(&str),
        health: Option<&crate::health::State>,
    ) {
        let (op, server) = &mut self.services[index];
        let op = *op;
        let mut request = match server.recv(Duration::ZERO) {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(_) => {
                log("memory service receive failed");
                return;
            }
        };
        let mut forgot = None;
        let result = op
            .line(request.caller.unit.as_deref(), request.body.take())
            .and_then(|line| {
                let answer = self.answer(&line, store, clock, health);
                if op != Operation::Recall {
                    self.clear_recalls();
                }
                log(&answer.log);
                forgot = answer.forgot;
                op.result(&answer.line)
            });
        if self.services[index].1.reply(request, result).is_err() {
            log("memory service reply failed");
        }
        self.tell(forgot, log);
    }
}

#[cfg(test)]
mod tests;
