//! Only the cloud unit may manage paired computers here. Pairing codes,
//! run credentials and the authenticated SDK session stay on their sockets.
use super::{Shared, admin_answer};
use lamp_bus::{
    Bus,
    service::{Server, Writer},
};
use serde_json::Value;
use std::{io, sync::Arc, time::Duration};

pub fn start(bus: &Bus, shared: Arc<Shared>) -> io::Result<()> {
    let mut server = Server::bind_private(
        bus,
        "control/admin",
        "lamp_msgs/ControlAdmin",
        "control",
        &[Writer::new("lamp-cloud.service", "lampos")],
    )?;
    std::thread::Builder::new()
        .name("control-admin".into())
        .spawn(move || {
            if let Err(error) = serve(&mut server, &shared) {
                eprintln!("lamp-control: control/admin stopped: {error}");
            }
        })?;
    Ok(())
}

fn serve(server: &mut Server, shared: &Shared) -> io::Result<()> {
    loop {
        if let Some(request) = server.recv(Duration::from_secs(30))? {
            let result = handle(shared, &request.body);
            // A disconnected caller must not stop the service or lose its replay cache.
            if let Err(error) = server.reply(request, result) {
                eprintln!("control: reply lost: {}", error.kind());
            }
        }
    }
}

fn handle(shared: &Shared, body: &Value) -> Result<Value, String> {
    // admin_answer also handles secrets and checks some verbs before others.
    // Never forward an object with a second verb, regardless of key order.
    let Some(object) = body.as_object() else {
        return Err("expected one operation".into());
    };
    let allowed = match object.len() {
        1 => matches!(
            object.keys().next().map(String::as_str),
            Some("features" | "clients" | "set_grants" | "revoke" | "take_back" | "cancel_code")
        ),
        2 => {
            object.get("take_back") == Some(&Value::Bool(true))
                && object.get("client").is_some_and(Value::is_string)
        }
        _ => false,
    };
    if !allowed {
        return Err("not allowed".into());
    }
    Ok(admin_answer(
        shared,
        &body.to_string(),
        false,
        crate::app_yes::Peer::Cloud,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_paired_computer_operations_cross_over() {
        let door = super::super::Door::new(
            "lamp-test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        );
        let shared = Shared::new(door, Box::new(crate::session::Unrouted), String::new());
        for body in [
            json!({"clients":true}),
            json!({"features":true}),
            json!({"set_grants":{"client":"unknown","grants":[]}}),
        ] {
            assert_eq!(
                handle(&shared, &body).unwrap(),
                admin_answer(
                    &shared,
                    &body.to_string(),
                    false,
                    crate::app_yes::Peer::Cloud
                )
            );
        }
        for body in [
            json!({"code":{}}),
            json!({"mint":{}}),
            json!({"end":{}}),
            json!({"clients":true,"code":{}}),
            json!({"take_back":true,"mint":{}}),
            json!({"task_yes_record":{}}),
            json!({"app_state":{}}),
            json!({}),
            json!(null),
        ] {
            assert!(handle(&shared, &body).is_err());
        }
    }
}
