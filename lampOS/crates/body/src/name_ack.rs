//! Shared opt-in for the silent name acknowledgement (#9315).
//! There is deliberately no guessed production score: replay qualification
//! supplies the explicit threshold before a holder enables the experiment.

/// Maximum additional upward pitch, in radians, before Body safety clamps.
pub const LIFT_RADIANS: f64 = 0.035;

pub const ENVIRONMENT: &str = "LAMP_NAME_ACK_NONVERBAL";
pub const SCORE_ENVIRONMENT: &str = "LAMP_NAME_ACK_SCORE";

pub fn enabled() -> bool {
    enabled_from(std::env::var(ENVIRONMENT).ok().as_deref())
}

pub fn enabled_from(value: Option<&str>) -> bool {
    value == Some("on")
}

pub fn score_from(value: Option<&str>) -> Option<f32> {
    let score = value?.parse::<f32>().ok()?;
    (score.is_finite() && score > 0.0 && score <= 1.0).then_some(score)
}

pub fn configured_score() -> Option<f32> {
    enabled().then(|| score_from(std::env::var(SCORE_ENVIRONMENT).ok().as_deref()))?
}

/// The experiment's Expression owner replaces the legacy unscored call
/// glance. Even absent/invalid score configuration must not fall back to it.
pub fn legacy_call_enabled(look_at_name: bool, experiment: bool) -> bool {
    look_at_name && !experiment
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_switch_and_finite_score_are_required() {
        assert!(enabled_from(Some("on")));
        for value in [None, Some(""), Some("ON"), Some("off"), Some("1")] {
            assert!(!enabled_from(value));
        }
        for value in [
            None,
            Some(""),
            Some("NaN"),
            Some("inf"),
            Some("0"),
            Some("-1"),
            Some("1.1"),
        ] {
            assert_eq!(score_from(value), None);
        }
        assert_eq!(score_from(Some("0.995")), Some(0.995));
        assert_eq!(score_from(Some("1")), Some(1.0));
    }

    #[test]
    fn new_owner_suppresses_the_old_glance_without_changing_off() {
        for configured in [false, true] {
            assert_eq!(legacy_call_enabled(configured, false), configured);
            assert!(!legacy_call_enabled(configured, true));
        }
    }
}
