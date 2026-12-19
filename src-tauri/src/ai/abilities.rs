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
    SEEN.locked().get_mut(key).is_some_and(|s| *s.flag(which))
}

/// Notes that model `key` did `which`; whether that is new.
pub fn remember(which: Ability, key: String) -> bool {
    !std::mem::replace(SEEN.locked().entry(key).or_default().flag(which), true)
}

/// Whether model `key` takes being asked for the usage, if it was asked once.
pub fn counts(key: &str) -> Option<bool> {
    SEEN.locked().get(key).and_then(|s| s.counts)
}

/// Notes whether model `key` takes being asked for the usage, over what was noted before.
pub fn set_counts(key: String, takes: bool) {
    SEEN.locked().entry(key).or_default().counts = Some(takes);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Ability; 6] =
        [Ability::NoTools, Ability::NoImages, Ability::NoSearch, Ability::Searched, Ability::ThinksAloud, Ability::GivesThinking];

    #[test]
    fn each_thing_is_noted_on_its_own() {
        for (i, which) in ALL.into_iter().enumerate() {
            let key = format!("http://abilities.test m{i}");
            assert!(remember(which, key.clone()), "{i}");
            assert!(!remember(which, key.clone()), "{i}");
            for (j, other) in ALL.into_iter().enumerate() {
                assert_eq!(knows(other, &key), i == j, "{i} {j}");
            }
            assert_eq!(counts(&key), None);
        }
    }

    #[test]
    fn each_model_on_its_own_and_counts_noted_over() {
        let (a, b) = ("http://counts.test m1".to_string(), "http://counts.test m2".to_string());
        remember(Ability::NoTools, a.clone());
        assert!(!knows(Ability::NoTools, &b));
        assert_eq!(counts(&a), None);
        set_counts(a.clone(), false);
        assert_eq!((counts(&a), counts(&b)), (Some(false), None));
        set_counts(a.clone(), true);
        assert_eq!(counts(&a), Some(true));
        // Noting the counts leaves what else was noted.
        assert!(knows(Ability::NoTools, &a));
    }
}
