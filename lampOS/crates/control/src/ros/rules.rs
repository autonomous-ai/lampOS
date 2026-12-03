//! The allow-list (`allow.rs`) as ten's feeds read it ([`feeds::Rules`]).
use super::allow::{Allow, Kind, Topic};
use super::feeds::{RuleKind, Rules, TopicRule};

/// The built-in allow-list as the feeds' rules.
pub struct AllowRules(pub &'static Allow);

fn rule_of(topic: &Topic) -> TopicRule {
    TopicRule {
        name: topic.name.clone(),
        type_: topic.type_name.clone(),
        kind: match topic.kind {
            Kind::Latest => RuleKind::Latest,
            Kind::Event => RuleKind::Event,
        },
        grant: topic.grant.map(|grant| grant.wire()).unwrap_or_default(),
        max_hz: f64::from(topic.max_hz),
        sensor: topic.sensor,
        repeat_s: topic.repeat.map(|every| every.as_secs() as u32),
    }
}

impl Rules for AllowRules {
    fn topic(&self, name: &str) -> Option<TopicRule> {
        self.0.topic(name).map(rule_of)
    }

    fn listed(&self, grants: &[String]) -> Vec<TopicRule> {
        self.0
            .topics()
            .iter()
            .map(rule_of)
            .filter(|rule| rule.grant.is_empty() || grants.contains(&rule.grant))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feeds_read_the_allow_list_with_its_grants_and_flags() {
        let rules = AllowRules(Allow::built_in());
        let presence = rules.topic("room/presence").unwrap();
        assert_eq!(presence.grant, "look");
        assert!(presence.sensor);
        assert_eq!(presence.kind, RuleKind::Latest);
        assert_eq!(presence.repeat_s, Some(1));
        assert!(rules.topic("voice/heard").is_none());
        let free: Vec<String> = rules.listed(&[]).into_iter().map(|r| r.name).collect();
        assert!(free.contains(&"light/state".to_owned()));
        assert!(!free.contains(&"room/presence".to_owned()));
        let look: Vec<String> = rules
            .listed(&["look".to_owned()])
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert!(look.contains(&"room/presence".to_owned()));
        assert!(!look.contains(&"camera/jpeg".to_owned()));
    }
}
