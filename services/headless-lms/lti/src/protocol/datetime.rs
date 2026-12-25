//! ISO 8601 times as the services write them. For `#[serde(with)]`.

use chrono::{DateTime, SecondsFormat, Utc};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serializer};

/// Accepts every offset the specification allows, also the hour-only `+00`.
fn parse(text: &str) -> Result<DateTime<Utc>, chrono::ParseError> {
    DateTime::parse_from_rfc3339(text)
        .or_else(|_| DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f%#z"))
        .map(|time| time.to_utc())
}

/// Always writes microseconds: scores must have sub-second precision.
pub fn serialize<S: Serializer>(time: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&time.to_rfc3339_opts(SecondsFormat::Micros, true))
}

/// Reads a time with any offset. An error if it has none.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<DateTime<Utc>, D::Error> {
    parse(&String::deserialize(deserializer)?).map_err(D::Error::custom)
}

/// Reads null and blank as `None`: platforms send them for a date that is not set.
pub mod optional {
    use super::*;

    /// Writes the time, or null.
    pub fn serialize<S: Serializer>(
        time: &Option<DateTime<Utc>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match time {
            Some(time) => super::serialize(time, serializer),
            None => serializer.serialize_none(),
        }
    }

    /// Reads a time, null or blank text. Other text is an error.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<DateTime<Utc>>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .filter(|text| !text.trim().is_empty())
            .map(|text| parse(&text).map_err(D::Error::custom))
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_of_the_specification_are_accepted() {
        let expected = parse("2017-04-16T18:54:36.736Z").unwrap();
        for text in [
            "2017-04-16T18:54:36.736+00:00",
            "2017-04-16T18:54:36.736+00",
            "2017-04-16T20:54:36.736+0200",
        ] {
            assert_eq!(parse(text), Ok(expected), "{text}");
        }
    }

    #[test]
    fn a_time_without_an_offset_is_refused() {
        assert!(parse("2017-04-16T18:54:36.736").is_err());
        assert!(parse("2017-04-16").is_err());
    }
}
