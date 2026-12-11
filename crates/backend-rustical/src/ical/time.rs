use super::Property;
use jiff::{SignedDuration, Timestamp, Zoned, civil, tz::TimeZone};
use mcp_backend_shared::errors::tool_invalid;
use rmcp::ErrorData;

/// A DATE or DATE-TIME value as stored: all-day, floating, resolved, or in an unknown zone.
#[derive(Clone, Debug)]
pub(crate) enum When {
    Date(civil::Date),
    Floating(civil::DateTime),
    Fixed(Zoned),
    Foreign(String, civil::DateTime),
}

fn digits(value: &str, at: usize, len: usize) -> Option<i16> {
    let part = value.get(at..at + len)?;
    part.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| part.parse().ok())?
}
fn date(value: &str) -> Option<civil::Date> {
    civil::Date::new(
        digits(value, 0, 4)?,
        digits(value, 4, 2)? as i8,
        digits(value, 6, 2)? as i8,
    )
    .ok()
}

impl When {
    pub fn parse(prop: &Property) -> Option<Self> {
        let value = prop.value.trim();
        if prop
            .param("VALUE")
            .is_some_and(|v| v.eq_ignore_ascii_case("DATE"))
            || value.len() == 8
        {
            return (value.len() == 8).then(|| date(value).map(Self::Date))?;
        }
        let (local, utc) = match value.strip_suffix(['Z', 'z']) {
            Some(rest) => (rest, true),
            None => (value, false),
        };
        if local.len() != 15 || local.as_bytes()[8] != b'T' {
            return None;
        }
        let dt = date(local)?.to_datetime(
            civil::Time::new(
                digits(local, 9, 2)? as i8,
                digits(local, 11, 2)? as i8,
                digits(local, 13, 2)?.min(59) as i8,
                0,
            )
            .ok()?,
        );
        if utc {
            return dt.to_zoned(TimeZone::UTC).ok().map(Self::Fixed);
        }
        match prop.param("TZID") {
            None => Some(Self::Floating(dt)),
            Some(tzid) => Some(match TimeZone::get(tzid.trim_start_matches('/')) {
                Ok(tz) => Self::Fixed(dt.to_zoned(tz).ok()?),
                Err(_) => Self::Foreign(tzid.to_owned(), dt),
            }),
        }
    }
    pub fn is_date(&self) -> bool {
        matches!(self, Self::Date(_))
    }
    /// Floating and unknown-zone times are read in `tz`, as RFC 5545 asks for floating time.
    pub fn instant(&self, tz: &TimeZone) -> Option<Timestamp> {
        match self {
            Self::Date(d) => d.to_zoned(tz.clone()).ok().map(|z| z.timestamp()),
            Self::Floating(dt) | Self::Foreign(_, dt) => {
                dt.to_zoned(tz.clone()).ok().map(|z| z.timestamp())
            }
            Self::Fixed(z) => Some(z.timestamp()),
        }
    }
    pub fn view(&self, tz: &TimeZone) -> String {
        match self {
            Self::Date(d) => d.to_string(),
            Self::Foreign(tzid, dt) => format!("{} {tzid}", dt.strftime("%Y-%m-%dT%H:%M:%S")),
            other => other
                .instant(tz)
                .map(|ts| rfc3339(&ts.to_zoned(tz.clone())))
                .unwrap_or_default(),
        }
    }
    /// The zone a stored time names, when it names one.
    pub fn zone_name(&self) -> Option<String> {
        match self {
            Self::Fixed(z) => z.time_zone().iana_name().map(str::to_owned),
            Self::Foreign(tzid, _) => Some(tzid.clone()),
            _ => None,
        }
    }
}

fn rfc3339(z: &Zoned) -> String {
    z.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// RFC 5545 duration; weeks and days count as 24 hours each.
pub(crate) fn duration(value: &str) -> Option<SignedDuration> {
    let (sign, rest) = match value.trim().as_bytes().first()? {
        b'-' => (-1, &value.trim()[1..]),
        b'+' => (1, &value.trim()[1..]),
        _ => (1, value.trim()),
    };
    let rest = rest.strip_prefix('P')?;
    let (mut secs, mut number, mut in_time) = (0i64, String::new(), false);
    for c in rest.chars() {
        let unit = match c {
            '0'..='9' => {
                number.push(c);
                continue;
            }
            'T' if !in_time && number.is_empty() => {
                in_time = true;
                continue;
            }
            'W' if !in_time => 604800,
            'D' if !in_time => 86400,
            'H' if in_time => 3600,
            'M' if in_time => 60,
            'S' if in_time => 1,
            _ => return None,
        };
        let n: i64 = std::mem::take(&mut number).parse().ok()?;
        secs = secs.checked_add(n.checked_mul(unit)?)?;
    }
    number
        .is_empty()
        .then(|| SignedDuration::from_secs(sign * secs))
}

pub(crate) fn stamp(ts: Timestamp) -> String {
    ts.strftime("%Y%m%dT%H%M%SZ").to_string()
}

/// A time zone name from a tool argument or the configured default.
pub(crate) fn zone(name: &str) -> Result<TimeZone, ErrorData> {
    let valid = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+-/".contains(&b));
    valid
        .then(|| TimeZone::get(name).ok())
        .flatten()
        .ok_or_else(|| tool_invalid(format!("unknown IANA time zone: {name}")))
}

/// A time a tool receives: a date, a wall-clock time in the call's zone, or an instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Date(civil::Date),
    Local(civil::DateTime),
    Instant(Timestamp),
}

pub(crate) fn parse_input(value: &str, label: &str) -> Result<Input, ErrorData> {
    let value = value.trim();
    let bad = || {
        tool_invalid(format!(
            "{label} must be YYYY-MM-DD, YYYY-MM-DDTHH:MM[:SS] or RFC 3339 with an offset"
        ))
    };
    if value.len() > 40 {
        return Err(bad());
    }
    if let Ok(ts) = value.parse::<Timestamp>() {
        return Ok(Input::Instant(ts));
    }
    match value.split_once('T') {
        Some((_, time)) if time.contains(['+', '-', 'Z', 'z', '[']) => Err(bad()),
        Some(_) => value.parse().map(Input::Local).map_err(|_| bad()),
        None => value.parse().map(Input::Date).map_err(|_| bad()),
    }
}

impl Input {
    pub fn is_date(&self) -> bool {
        matches!(self, Self::Date(_))
    }
    pub fn instant(&self, tz: &TimeZone) -> Result<Timestamp, ErrorData> {
        let local = match self {
            Self::Instant(ts) => return Ok(*ts),
            Self::Date(d) => d.to_datetime(civil::Time::midnight()),
            Self::Local(dt) => *dt,
        };
        local
            .to_zoned(tz.clone())
            .map(|z| z.timestamp())
            .map_err(|_| tool_invalid("time is out of range"))
    }
    /// Stores dates as VALUE=DATE, UTC with Z and other zones as a TZID reference (RFC 7809).
    pub fn property(
        &self,
        name: &str,
        tz: &TimeZone,
        tz_name: &str,
    ) -> Result<Property, ErrorData> {
        if let Self::Date(d) = self {
            return Ok(
                Property::new(name, d.strftime("%Y%m%d").to_string()).with_param("VALUE", "DATE")
            );
        }
        let zoned = self.instant(tz)?.to_zoned(tz.clone());
        if tz_name == "UTC" || tz_name == "Etc/UTC" {
            return Ok(Property::new(name, stamp(zoned.timestamp())));
        }
        let local = zoned.datetime().strftime("%Y%m%dT%H%M%S").to_string();
        Ok(Property::new(name, local).with_param("TZID", tz_name))
    }
}
