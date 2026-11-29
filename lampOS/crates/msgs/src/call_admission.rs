//! Observation of the simple-call rule's decision, never authority for voice.
use crate::{ClockStamp, Invalid};
use lamp_bus::{Declaration, Kind, Message};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallAdmissionEvent {
    HeyLamp,
    /// A tap or computer-opened call cancels a pending face turn but starts none.
    OtherCall,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallAdmission {
    /// Time of the rule's admission, not acoustic call end or publication.
    pub stamp: ClockStamp,
    /// The publisher boot; request numbers alone do not survive a restart.
    pub session_id: String,
    pub request: u64,
    pub event: CallAdmissionEvent,
}

impl CallAdmission {
    pub const TYPE: &str = "lamp_msgs/CallAdmission";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "voice/call/admitted";
    pub const MAX_AGE_US: u64 = 500_000;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event)
            .lasting(std::time::Duration::from_micros(Self::MAX_AGE_US))
    }

    pub fn check(&self) -> Result<(), Invalid> {
        self.stamp.check()?;
        if self.stamp.at_us == 0 || self.stamp.sequence == 0 {
            return Err(Invalid("call admission needs a time and sequence".into()));
        }
        if self.session_id.len() != 16
            || !self.session_id.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(Invalid("call session must be the publisher boot".into()));
        }
        if self.request == 0 && self.event != CallAdmissionEvent::Cancelled {
            return Err(Invalid("an opening call needs a request".into()));
        }
        Ok(())
    }
}

/// Read one voice publisher in order. Duplicate requests cannot reopen work,
/// even if redelivered with a new bus sequence or after a stop.
#[derive(Default)]
pub struct CallStream {
    session: Option<String>,
    sequence: u64,
    request: u64,
}
impl CallStream {
    pub fn take(
        &mut self,
        message: &Message,
        clock: &str,
        now_us: u64,
    ) -> Result<Option<CallAdmission>, Invalid> {
        let call = message
            .parse::<CallAdmission>()
            .map_err(|_| Invalid("invalid call receipt".into()))?;
        call.check()?;
        if message.expired
            || message.gap > 0
            || message.publisher_restarted
            || message.header.source != "voice"
            || message.header.clock.as_deref() != Some(clock)
            || call.session_id != message.header.boot
            || call.stamp.clock_id != clock
            || call.stamp.sequence != message.header.seq
            || call.stamp.at_us != message.header.at_us
            || call.stamp.at_us > now_us
            || now_us - call.stamp.at_us >= CallAdmission::MAX_AGE_US
            || self
                .session
                .as_ref()
                .is_some_and(|boot| boot != &call.session_id)
        {
            return Err(Invalid("call receipt is discontinuous or expired".into()));
        }
        if self.session.is_none() {
            self.session = Some(call.session_id.clone());
        }
        if call.stamp.sequence <= self.sequence {
            return Ok(None);
        }
        self.sequence = call.stamp.sequence;
        if call.event != CallAdmissionEvent::Cancelled && call.request <= self.request {
            return Ok(None);
        }
        self.request = self.request.max(call.request);
        Ok(Some(call))
    }
}
