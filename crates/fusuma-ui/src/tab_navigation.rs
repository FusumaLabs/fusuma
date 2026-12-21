//! Allocation-free decisions for a horizontal tab strip.
//!
//! This file is kept separate until the hierarchy-owned focus and semantic seams can be integrated. Callers pass the
//! bar's actual tab nodes in sibling order and send the existing selection action. No selection is changed here.

/// The tab-bar keys, independent of host key representations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabKey {
    Previous,
    Next,
    First,
    Last,
}

/// The group's single tab stop: the enabled selected node, otherwise its first enabled member.
/// `items` must contain unique members of this group only; `enabled` also excludes hidden nodes.
pub(crate) fn tab_stop<T, I, F>(items: I, selected: Option<T>, mut enabled: F) -> Option<T>
where
    T: Copy + Eq,
    I: IntoIterator<Item = T>,
    F: FnMut(T) -> bool,
{
    let mut first = None;
    for item in items {
        if enabled(item) {
            first = first.or(Some(item));
            if Some(item) == selected {
                return Some(item);
            }
        }
    }
    first
}

/// Decide a new selection request, not the current selection. Each key traverses the actual sibling iterator **once**,
/// needs no buffer or allocation, wraps within this group only, and never emits a redundant selection request.
/// `items` must contain unique members of this group only; `enabled` also excludes hidden nodes. A stale current node is
/// treated as absent; arrows then enter at the corresponding end.
pub(crate) fn navigate<T, I, F>(
    items: I,
    current: Option<T>,
    key: TabKey,
    mut enabled: F,
) -> Option<T>
where
    T: Copy + Eq,
    I: IntoIterator<Item = T>,
    F: FnMut(T) -> bool,
{
    let (mut first, mut last, mut before, mut after) = (None, None, None, None);
    let mut seen = false;
    for item in items {
        let is_current = Some(item) == current;
        if is_current {
            seen = true;
        }
        if enabled(item) {
            first = first.or(Some(item));
            last = Some(item);
            if !is_current {
                if seen {
                    after = after.or(Some(item));
                } else {
                    before = Some(item);
                }
            }
        }
    }
    let target = match key {
        TabKey::Previous => before.or(last),
        TabKey::Next => after.or(first),
        TabKey::First => first,
        TabKey::Last => last,
    };
    target.filter(|item| Some(*item) != current)
}

#[cfg(test)]
mod tests {
    use super::{TabKey, navigate, tab_stop};

    #[test]
    fn regression_empty_and_disabled_groups_do_not_trap_or_send_an_action() {
        assert_eq!(tab_stop(0..0, None, |_| panic!("empty")), None);
        assert_eq!(
            navigate(0..0, None, TabKey::Next, |_| panic!("empty")),
            None
        );
        assert_eq!(tab_stop(0..3, Some(1), |_| false), None);
        for key in [TabKey::Previous, TabKey::Next, TabKey::First, TabKey::Last] {
            assert_eq!(navigate(0..3, Some(1), key, |_| false), None);
        }
    }

    #[test]
    fn regression_single_enabled_tab_never_emits_a_redundant_action() {
        for key in [TabKey::Previous, TabKey::Next, TabKey::First, TabKey::Last] {
            assert_eq!(navigate(0..3, Some(1), key, |i| i == 1), None);
            assert_eq!(navigate(0..3, Some(0), key, |i| i == 1), Some(1));
        }
        assert_eq!(tab_stop(0..3, Some(0), |i| i == 1), Some(1));
    }

    #[test]
    fn regression_arrows_wrap_and_home_end_are_scoped_to_enabled_members() {
        let enabled = |i| i != 1 && i != 3;
        assert_eq!(navigate(0..5, Some(0), TabKey::Next, enabled), Some(2));
        assert_eq!(navigate(0..5, Some(0), TabKey::Previous, enabled), Some(4));
        assert_eq!(navigate(0..5, Some(4), TabKey::Next, enabled), Some(0));
        assert_eq!(navigate(0..5, Some(2), TabKey::First, enabled), Some(0));
        assert_eq!(navigate(0..5, Some(2), TabKey::Last, enabled), Some(4));
        assert_eq!(navigate(0..5, Some(0), TabKey::First, enabled), None);
        assert_eq!(navigate(0..5, Some(4), TabKey::Last, enabled), None);
    }

    #[test]
    fn regression_stale_and_missing_current_enter_at_the_expected_end() {
        for current in [None, Some(10), Some(usize::MAX)] {
            assert_eq!(navigate(0..3, current, TabKey::Next, |i| i > 0), Some(1));
            assert_eq!(
                navigate(0..3, current, TabKey::Previous, |i| i > 0),
                Some(2)
            );
            assert_eq!(tab_stop(0..3, current, |i| i > 0), Some(1));
        }
    }

    #[test]
    fn regression_matches_independent_candidate_sequences_for_every_small_group() {
        // Construct explicit candidate sequences instead of relying on the production traversal.
        for len in 0..=7 {
            for mask in 0..(1usize << len) {
                for current in (0..len).map(Some).chain([None, Some(usize::MAX)]) {
                    let live = current.filter(|&i| i < len);
                    let enabled = |i: usize| mask & (1usize << i) != 0;
                    for key in [TabKey::Previous, TabKey::Next, TabKey::First, TabKey::Last] {
                        let candidates: std::vec::Vec<_> = match key {
                            TabKey::First => (0..len).collect(),
                            TabKey::Last => (0..len).rev().collect(),
                            TabKey::Next => {
                                let start = live.map_or(0, |i| (i + 1) % len);
                                (0..len).map(|d| (start + d) % len).collect()
                            }
                            TabKey::Previous => {
                                let start =
                                    live.map_or(len.saturating_sub(1), |i| (i + len - 1) % len);
                                (0..len).map(|d| (start + len - d) % len).collect()
                            }
                        };
                        let expected = candidates
                            .into_iter()
                            .find(|&i| enabled(i))
                            .filter(|&i| Some(i) != live);
                        assert_eq!(
                            navigate(0..len, current, key, enabled),
                            expected,
                            "len {len}, mask {mask}, current {current:?}, {key:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn regression_non_numeric_stable_ids_and_one_pass() {
        let items = [70001_u32, 4_000_000_000, 42, 0];
        let mut calls = 0;
        let next = navigate(items, Some(4_000_000_000), TabKey::Next, |id| {
            calls += 1;
            id != 42
        });
        assert_eq!(next, Some(0));
        assert_eq!(calls, items.len());
        assert_eq!(
            tab_stop(items, Some(4_000_000_000), |_| true),
            Some(4_000_000_000)
        );
    }
}
