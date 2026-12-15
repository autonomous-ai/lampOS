//! Calls on private services share a wire type. The topic identifies
//! the service. No operation, payload or caller identifier crosses over.
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
#[repr(u8)]
pub enum ServiceResult {
    Success = 0,
    Refused = 1,
    StorageFault = 2,
    WriteFailed = 3,
}

impl From<ServiceResult> for u8 {
    fn from(result: ServiceResult) -> Self {
        result as u8
    }
}

impl TryFrom<u8> for ServiceResult {
    type Error = &'static str;
    fn try_from(code: u8) -> Result<Self, Self::Error> {
        match code {
            0 => Ok(Self::Success),
            1 => Ok(Self::Refused),
            2 => Ok(Self::StorageFault),
            3 => Ok(Self::WriteFailed),
            _ => Err("unknown service result"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceCall {
    pub started_us: u64,
    pub duration_us: u64,
    pub result: ServiceResult,
}

impl ServiceCall {
    pub const TYPE: &str = "lamp_msgs/ServiceCall";
    pub const VERSION: u32 = 1;
    pub const MEMORY_FORGET: &str = "memory/forget_calls";

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_calls_are_declared_and_reject_unknown_codes() {
        assert_eq!(
            crate::declaration_of(ServiceCall::MEMORY_FORGET),
            Some(ServiceCall::declaration())
        );
        for code in 0..=3 {
            let result: ServiceResult = serde_json::from_str(&code.to_string()).unwrap();
            assert_eq!(serde_json::to_string(&result).unwrap(), code.to_string());
        }
        assert!(serde_json::from_str::<ServiceResult>("4").is_err());
    }
}
