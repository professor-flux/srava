//! Two pure functions: state → `Panel`, and state → the panel only
//! when it differs from the one last shown.

use core::cmp::Ordering;

use agent_client_protocol_schema::v1::SessionInfo;

use crate::contract::{Listing, Panel};
use crate::state::{Listed, State};

/// The panel, when it differs from the one last shown, which it then is.
pub(crate) fn fresh(state: &mut State) -> Option<Panel> {
    let now = panel(state);
    if state.shown.as_ref() == Some(&now) {
        return None;
    }
    state.shown = Some(now.clone());
    Some(now)
}

/// How many listed sessions a panel shows at most.
///
/// Choosing is picking a recent session out of a handful, not reading an
/// archive: twenty fills the list without scrolling becoming the task, and
/// `more` says there are others.
pub(crate) const MOST: usize = 20;

pub(crate) fn panel(state: &State) -> Panel {
    Panel {
        listing: listing(&state.listed, state.pages),
        open: state.open().to_vec(),
        current: state.current().cloned(),
        loading: state.loading.iter().map(|(id, _)| id.clone()).collect(),
        asking: state.out > 0,
        refused: state.refused.clone(),
    }
}

/// The most recently active first, at most `pages` pages of `MOST`, and
/// whether more remain: held but not yet shown, or the agent's to fetch.
fn listing(listed: &Listed, pages: usize) -> Listing {
    match listed {
        Listed::Unasked => Listing::Unasked,
        Listed::Failed(why) => Listing::Failed(why.clone()),
        Listed::Answered { sessions, cursor } => {
            let mut shown = sessions.clone();
            shown.sort_by(newest_first);
            let window = pages.saturating_mul(MOST);
            let more = cursor.is_some() || shown.len() > window;
            shown.truncate(window);
            Listing::Listed(shown, more)
        }
    }
}

/// Most recent first, by the instant the agent's time names. A time this
/// build cannot read is no reason to drop a session: it sorts after every
/// one that can be read, by its text; one with no time sorts last — there
/// is nothing to compare, which is not the same as long ago.
fn newest_first(a: &SessionInfo, b: &SessionInfo) -> Ordering {
    fn when(s: &SessionInfo) -> Option<(Option<(i64, u32)>, &str)> {
        s.updated_at.as_deref().map(|text| (instant(text), text))
    }
    match (when(a), when(b)) {
        (Some((Some(a), _)), Some((Some(b), _))) => b.cmp(&a),
        (Some((Some(_), _)), Some((None, _))) | (Some(_), None) => Ordering::Less,
        (Some((None, _)), Some((Some(_), _))) | (None, Some(_)) => Ordering::Greater,
        (Some((None, a)), Some((None, b))) => b.cmp(a),
        (None, None) => Ordering::Equal,
    }
}

/// The instant an ACP time names, as seconds and nanoseconds since the Unix
/// epoch, UTC: RFC 3339 (`YYYY-MM-DDTHH:MM:SS[.f](Z|±HH:MM)`), or a bare
/// date, read as its midnight UTC. `None` for anything else.
fn instant(text: &str) -> Option<(i64, u32)> {
    let number = |part: &str| -> Option<i64> {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let at = |part: &str, index: usize| part.as_bytes().get(index).copied();

    let date = text.get(..10)?;
    if at(date, 4) != Some(b'-') || at(date, 7) != Some(b'-') {
        return None;
    }
    let (year, month, day) = (
        number(&date[..4])?,
        number(&date[5..7])?,
        number(&date[8..])?,
    );
    if !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    let midnight = days(year, month, day) * 86_400;
    let rest = &text[10..];
    if rest.is_empty() {
        return Some((midnight, 0));
    }

    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let clock = rest.get(..8)?;
    if at(clock, 2) != Some(b':') || at(clock, 5) != Some(b':') {
        return None;
    }
    let (hour, minute, second) = (
        number(&clock[..2])?,
        number(&clock[3..5])?,
        number(&clock[6..])?,
    );
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut rest = &rest[8..];
    let mut nanos = 0_u32;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        let kept = fraction
            .get(..digits.min(9))
            .filter(|kept| !kept.is_empty())?;
        let scale = 10_u32.pow(9 - u32::try_from(kept.len()).ok()?);
        nanos = kept.parse::<u32>().ok()? * scale;
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ => {
            let sign = match at(rest, 0)? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            if rest.len() != 6 || at(rest, 3) != Some(b':') {
                return None;
            }
            let (hours, minutes) = (number(&rest[1..3])?, number(&rest[4..])?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            sign * (hours * 3_600 + minutes * 60)
        }
    };
    Some((
        midnight + hour * 3_600 + minute * 60 + second - offset,
        nanos,
    ))
}

/// The Gregorian month's length: leap February is 29 days (divisible by 4,
/// except a century unless divisible by 400), plain February 28, the
/// 30-day months 30, and every other month 31.
const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Days from 1970-01-01 to a proleptic Gregorian date (H. Hinnant's
/// `days_from_civil`).
const fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::contract::SessionId;
    use crate::state::Listed;

    fn listed(sessions: Vec<SessionInfo>, cursor: Option<&str>) -> State {
        let mut state = State::new(PathBuf::from("/work"));
        state.listed = Listed::Answered {
            sessions,
            cursor: cursor.map(str::to_owned),
        };
        state
    }

    fn info(id: &str, updated: Option<&str>) -> SessionInfo {
        SessionInfo::new(SessionId::new(id), "/work").updated_at(updated.map(str::to_owned))
    }

    #[test]
    fn carried_an_empty_list_and_a_failed_list_are_different_listings() {
        let empty = panel(&listed(Vec::new(), None));
        let mut failing = State::new(PathBuf::from("/work"));
        failing.listed = Listed::Failed("cannot list".to_owned());

        assert_eq!(empty.listing, Listing::Listed(Vec::new(), false));
        assert_eq!(
            panel(&failing).listing,
            Listing::Failed("cannot list".to_owned())
        );
    }

    #[test]
    fn carried_nothing_asked_is_unasked() {
        assert_eq!(
            panel(&State::new(PathBuf::from("/work"))).listing,
            Listing::Unasked
        );
    }

    #[test]
    fn the_panel_lists_the_most_recent_twenty_and_says_there_are_more() {
        let sessions = (0..25)
            .map(|n| {
                info(
                    &format!("s{n}"),
                    Some(&format!("2026-09-{:02}T00:00:00Z", n + 1)),
                )
            })
            .collect();

        let Listing::Listed(shown, more) = panel(&listed(sessions, None)).listing else {
            panic!("listed");
        };

        assert_eq!(shown.len(), MOST);
        assert!(more, "five were left out and the panel did not say so");
        assert_eq!(shown[0].session_id, SessionId::new("s24"), "newest first");
    }

    #[test]
    fn a_session_with_no_time_sorts_after_those_with_one() {
        let Listing::Listed(shown, _) = panel(&listed(
            vec![info("never", None), info("once", Some("2026-01-01"))],
            None,
        ))
        .listing
        else {
            panic!("listed");
        };
        assert_eq!(shown[0].session_id, SessionId::new("once"));
    }

    #[test]
    fn the_panel_sorts_by_the_instant_across_offsets() {
        // 10:00 at +05:30 is 04:30Z, earlier than 05:00Z, though it sorts later as text.
        let Listing::Listed(shown, _) = panel(&listed(
            vec![
                info("east", Some("2026-09-24T10:00:00+05:30")),
                info("utc", Some("2026-09-24T05:00:00Z")),
            ],
            None,
        ))
        .listing
        else {
            panic!("listed");
        };
        assert_eq!(shown[0].session_id, SessionId::new("utc"));
    }

    #[test]
    fn a_time_that_cannot_be_read_sorts_after_those_that_can_and_before_none() {
        let Listing::Listed(shown, _) = panel(&listed(
            vec![
                info("none", None),
                info("odd", Some("last tuesday")),
                info("read", Some("2020-01-01T00:00:00.5Z")),
            ],
            None,
        ))
        .listing
        else {
            panic!("listed");
        };
        let order: Vec<_> = shown.iter().map(|s| s.session_id.clone()).collect();
        assert_eq!(
            order,
            [
                SessionId::new("read"),
                SessionId::new("odd"),
                SessionId::new("none")
            ]
        );
    }

    #[test]
    fn an_instant_is_read_from_rfc_3339_and_a_bare_date() {
        assert_eq!(instant("1970-01-01T00:00:00Z"), Some((0, 0)));
        assert_eq!(instant("1970-01-01T05:30:00+05:30"), Some((0, 0)));
        assert_eq!(instant("1969-12-31T19:00:00-05:00"), Some((0, 0)));
        assert_eq!(instant("1970-01-02"), Some((86_400, 0)));
        assert_eq!(
            instant("2000-03-01T00:00:00.25z"),
            Some((951_868_800, 250_000_000))
        );
        assert_eq!(instant("2026-13-01T00:00:00Z"), None);
        assert_eq!(instant("yesterday"), None);
        assert_eq!(instant("2026-02-29"), None);
        assert_eq!(instant("2026-04-31"), None);
        assert_eq!(instant("1900-02-29"), None);
        assert_eq!(instant("2000-02-29T00:00:00Z"), Some((951_782_400, 0)));
    }

    #[test]
    fn carried_another_page_is_more() {
        let Listing::Listed(_, more) =
            panel(&listed(vec![info("a", None)], Some("page-2"))).listing
        else {
            panic!("listed");
        };
        assert!(more);
    }

    /// A second page shows a second page's worth: the window a person has
    /// asked to see, not the first `MOST` again.
    #[test]
    fn paging_a_second_page_shows_up_to_two_pages_worth() {
        let sessions = (0..25)
            .map(|n| {
                info(
                    &format!("s{n}"),
                    Some(&format!("2026-09-{:02}T00:00:00Z", n + 1)),
                )
            })
            .collect();
        let mut state = listed(sessions, None);
        state.pages = 2;

        let Listing::Listed(shown, more) = panel(&state).listing else {
            panic!("listed");
        };

        assert_eq!(shown.len(), 25, "a second page did not reveal the rest");
        assert!(!more, "everything held was shown, but more was still said");
    }

    /// The agent's own cursor says there is more, whatever the window: a
    /// window wide enough to show everything held does not hide that the
    /// agent has further pages of its own.
    #[test]
    fn paging_the_agents_cursor_says_there_is_more_even_inside_a_wide_window() {
        let mut state = listed(vec![info("a", None)], Some("page-2"));
        state.pages = 5;

        let Listing::Listed(_, more) = panel(&state).listing else {
            panic!("listed");
        };

        assert!(more, "a cursor from the agent was dropped");
    }

    #[test]
    fn the_panel_shows_what_is_open_current_loading_asking_and_refused() {
        let mut state = State::new(PathBuf::from("/work"));
        state.opened(SessionId::new("s1"), crate::state::Replayed::default());
        state.set_current(Some(SessionId::new("s1")));
        state
            .loading
            .push((SessionId::new("s2"), crate::state::Replayed::default()));
        state.out = 1;
        state.refused = Some("no".to_owned());

        let shown = panel(&state);

        assert_eq!(shown.open.len(), 1);
        assert_eq!(shown.current, Some(SessionId::new("s1")));
        assert_eq!(shown.loading, [SessionId::new("s2")]);
        assert!(shown.asking);
        assert_eq!(shown.refused.as_deref(), Some("no"));
    }

    #[test]
    fn a_panel_is_fresh_once_until_it_changes() {
        let mut state = State::new(PathBuf::from("/work"));
        assert!(fresh(&mut state).is_some());
        assert!(fresh(&mut state).is_none());
        state.out = 1;
        assert!(fresh(&mut state).is_some_and(|shown| shown.asking));
    }
}
