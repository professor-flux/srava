//! Validated names and paths. Each type has one constructor, `parse`, and
//! deserializes through it, so an invalid value cannot exist past the edge.

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::fmt;
use std::path::{Component, Path};

/// A value that failed its type's rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    pub what: &'static str,
    pub value: String,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {}: {:?}", self.what, self.value)
    }
}

impl std::error::Error for Invalid {}

macro_rules! validated {
    ($(#[$doc:meta])* $name:ident, $what:literal, $schema:tt, $rule:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, Invalid> {
                let value = value.into();
                let rule: fn(&str) -> bool = $rule;
                if rule(&value) {
                    Ok(Self(value))
                } else {
                    Err(Invalid { what: $what, value })
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Self::parse(String::deserialize(d)?).map_err(serde::de::Error::custom)
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                json_schema!($schema)
            }
        }
    };
}

validated!(
    /// A box's name; it becomes a folder under `boxes/`. Cannot start with
    /// `-`, so it is never read as a flag.
    BoxName, "box name",
    { "type": "string", "pattern": "^[a-z0-9][a-z0-9-]{0,63}$" },
    |v| (1..=64).contains(&v.len())
        && matches!(v.as_bytes()[0], b'a'..=b'z' | b'0'..=b'9')
        && v.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
);

validated!(
    /// An environment variable name.
    EnvName, "environment variable name",
    { "type": "string", "pattern": "^[A-Z_][A-Z0-9_]*$" },
    |v| {
        let mut b = v.bytes();
        matches!(b.next(), Some(c) if c.is_ascii_uppercase() || c == b'_')
            && b.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    }
);

validated!(
    /// An MCP server's name; it becomes a key in each agent's config.
    /// Cannot start with `-`, so it is never read as a flag.
    ServerName, "MCP server name",
    { "type": "string", "pattern": "^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$" },
    |v| (1..=64).contains(&v.len())
        && v.as_bytes()[0].is_ascii_alphanumeric()
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
);

validated!(
    /// An `http` or `https` URL with a host: every character is printable
    /// ASCII with no whitespace, and the first character after `://` is
    /// ASCII alphanumeric or `[` (an IPv6 host). The schema pattern below
    /// must be kept equivalent to this rule by hand (design §11, A11).
    HttpUrl, "HTTP URL",
    { "type": "string", "pattern": "^https?://[A-Za-z0-9\\[][!-~]*$" },
    |v| ["http://", "https://"]
        .iter()
        .find_map(|s| v.strip_prefix(s))
        .is_some_and(|rest| {
            matches!(rest.chars().next(), Some(c) if c.is_ascii_alphanumeric() || c == '[')
                && rest.chars().all(|c| ('!'..='~').contains(&c))
        })
);

validated!(
    /// An absolute path with no `..` component.
    AbsPath, "absolute path",
    {
        "type": "string",
        "pattern": "^/",
        "not": { "pattern": "(^|/)\\.\\.(/|$)" },
        "description": "An absolute path with no `..` component"
    },
    |v| {
        let p = Path::new(v);
        p.is_absolute() && !p.components().any(|c| matches!(c, Component::ParentDir))
    }
);

impl AbsPath {
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }

    /// `rel` comes from the registry only;
    /// `registry::tests::roots_and_scrub_are_valid_and_disjoint` keeps it
    /// relative and free of `..`.
    pub fn join(&self, rel: &str) -> AbsPath {
        assert!(
            !Path::new(rel).is_absolute() && !rel.split('/').any(|c| c == ".."),
            "registry path {rel:?} must be relative without `..`"
        );
        if rel.is_empty() {
            return self.clone();
        }
        AbsPath(self.as_path().join(rel).to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_name_accepts_lowercase_digits_dash() {
        assert_eq!(BoxName::parse("research-2").unwrap().as_str(), "research-2");
    }

    #[test]
    fn box_name_rejects_path_like_values() {
        for bad in ["", "..", "a/b", "Default", "a b", &"a".repeat(65)] {
            assert!(BoxName::parse(bad).is_err(), "accepted {bad:?}");
        }
        assert!(BoxName::parse("a".repeat(64)).is_ok());
    }

    #[test]
    fn box_name_rejects_a_leading_dash() {
        for bad in ["-rf", "-", "--help"] {
            assert!(BoxName::parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn server_name_rejects_a_leading_dash() {
        for bad in ["-rf", "-", "--help"] {
            assert!(ServerName::parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn env_name_follows_the_shell_rule() {
        for good in ["A", "_X", "ANTHROPIC_API_KEY", "K9"] {
            assert!(EnvName::parse(good).is_ok(), "rejected {good:?}");
        }
        for bad in ["", "9K", "api_key", "API-KEY", "A B"] {
            assert!(EnvName::parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn server_name_is_a_config_key() {
        assert!(ServerName::parse("my-server_1").is_ok());
        for bad in ["", "a.b", "a b", "a/b"] {
            assert!(ServerName::parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn http_url_needs_a_scheme_and_host() {
        assert!(HttpUrl::parse("https://example.com/mcp").is_ok());
        assert!(HttpUrl::parse("http://[::1]:8080/").is_ok());
        for bad in [
            "",
            "example.com",
            "https://",
            "ftp://x",
            "https:///x",
            "https://a b",
            "https://?",
            "http://#",
            "https://:80",
            "https://a\u{FEFF}b",
        ] {
            assert!(HttpUrl::parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn abs_path_is_absolute_without_parent_steps() {
        assert!(AbsPath::parse("/home/u/skills/hello").is_ok());
        for bad in ["", "skills/hello", "/home/u/../etc"] {
            assert!(AbsPath::parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn abs_path_join_stays_under_its_base() {
        let base = AbsPath::parse("/b/home").unwrap();
        assert_eq!(base.join(".claude").as_str(), "/b/home/.claude");
        assert_eq!(base.join("").as_str(), "/b/home");
    }

    #[test]
    fn deserializing_goes_through_parse() {
        assert!(serde_json::from_str::<BoxName>("\"ok\"").is_ok());
        assert!(serde_json::from_str::<BoxName>("\"../x\"").is_err());
    }
}
