//! One module per surface: its window's renderer, and in its `contract` its
//! typed messages and its command.

pub(crate) mod answer;
pub(crate) mod consent;
pub(crate) mod listening;
pub(crate) mod overlay;
pub(crate) mod sessions;
pub(crate) mod settings;

#[cfg(test)]
mod tests {
    use super::{answer, consent, listening, overlay, sessions, settings};

    /// A message's window is the label of the webview that invoked its
    /// command, and nothing else names one: not anything in what a page
    /// sends.
    #[test]
    fn a_message_is_attributed_to_the_webview_it_came_from() {
        let specs = [
            overlay::SPEC,
            listening::SPEC,
            consent::SPEC,
            answer::SPEC,
            sessions::SPEC,
            settings::SPEC,
        ];
        for spec in specs {
            for other in specs {
                assert_eq!(spec.speaks(other.label), spec.label == other.label);
            }
            assert!(!spec.speaks("srava://post/consent"));
            assert!(!spec.speaks(""));
        }
        assert!(!consent::SPEC.speaks("Consent"));

        // What a page sends carries no window: a post that claims one reads
        // as the same message without it.
        let claimed: consent::contract::ConsentSaid = serde_json::from_value(serde_json::json!({
            "kind": "chose", "window": "consent", "draw": 1, "id": 1, "option": "allow",
        }))
        .expect("an extra field is not a window");
        assert!(matches!(
            claimed,
            consent::contract::ConsentSaid::Chose { .. }
        ));
    }
}
