//! What models were seen to do or to turn down, as "address model" (`Target::key`): they are
//! asked accordingly from then on, until the pet restarts. One place for all of it, rather
//! than a set for each.

use crate::lock::Locked;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Something a model was seen to do or to turn down.
#[derive(Clone, Copy)]
pub enum Ability {
    /// Turned the screenshot tool down: asked without tools.
    NoTools,
    /// Turned a screenshot down: asked without the screenshot tool.
    NoImages,
    /// Turned the provider's web search down (a provider may have it for some of its models
    /// only): asked without it.
    NoSearch,
    /// Has searched: one that turns a request down later did so for something else, and
    /// keeps its search.
    Searched,
    /// Wrote its thinking into the text with nothing but its end marked (`Thoughts`): what it
    /// said before it broke off may be that, so it starts over rather than going on from
    /// there (`Going::half`).
    ThinksAloud,
    /// Gave its thinking as `thought::FIELD`.
    GivesThinking,
}

#[derive(Clone, Copy, Default)]
struct Seen {
    no_tools: bool,
    no_images: bool,
    no_search: bool,
    searched: bool,
    thinks_aloud: bool,
    gives_thinking: bool,
    /// Whether it takes being asked for the usage; none until it was asked once. One that
    /// turned it down is asked without it.
    counts: Option<bool>,
}

impl Seen {
    fn flag(&mut self, which: Ability) -> &mut bool {
        match which {
            Ability::NoTools => &mut self.no_tools,
            Ability::NoImages => &mut self.no_images,
            Ability::NoSearch => &mut self.no_search,
            Ability::Searched => &mut self.searched,
            Ability::ThinksAloud => &mut self.thinks_aloud,
            Ability::GivesThinking => &mut self.gives_thinking,
        }
    }
}

static SEEN: Mutex<BTreeMap<String, Seen>> = Mutex::new(BTreeMap::new());

/// Whether model `key` was seen to do `which`.
pub fn knows(which: Ability, key: &str) -> bool {
    SEEN.lock().is_ok_and(|mut m| m.get_mut(key).is_some_and(|s| *s.flag(which)))
}

/// Notes that model `key` did `which`; whether that is new.
pub fn remember(which: Ability, key: String) -> bool {
    SEEN.lock().is_ok_and(|mut m| !std::mem::replace(m.entry(key).or_default().flag(which), true))
}

/// Whether model `key` takes being asked for the usage, if it was asked once.
pub fn counts(key: &str) -> Option<bool> {
    SEEN.locked().get(key).and_then(|s| s.counts)
}

pub fn set_counts(key: String, takes: bool) {
    SEEN.locked().entry(key).or_default().counts = Some(takes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_and_each_thing_on_its_own() {
        let (a, b) = ("http://a.test m1".to_string(), "http://a.test m2".to_string());
        assert!(!knows(Ability::NoTools, &a));
        assert!(remember(Ability::NoTools, a.clone()));
        assert!(!remember(Ability::NoTools, a.clone()));
        assert!(knows(Ability::NoTools, &a));
        assert!(!knows(Ability::NoImages, &a) && !knows(Ability::NoTools, &b));
        assert_eq!(counts(&a), None);
        set_counts(a.clone(), false);
        assert_eq!((counts(&a), counts(&b)), (Some(false), None));
        assert!(knows(Ability::NoTools, &a));
    }
}
