use super::Dav;
use rmcp::ErrorData;
use url::Url;

/// A calendar collection, named to tools as `<principal>/<calendar>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CalendarRef {
    pub principal: String,
    pub calendar: String,
}

fn is_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.chars().any(char::is_control)
}

/// Object names come from tools and upstream hrefs; neither may climb out of a calendar.
pub(crate) fn is_object_id(value: &str) -> bool {
    is_segment(value) && !value.ends_with(".ics")
}

impl CalendarRef {
    pub fn parse(id: &str) -> Option<Self> {
        let (principal, calendar) = id.split_once('/')?;
        (is_segment(principal) && is_segment(calendar)).then(|| Self {
            principal: principal.into(),
            calendar: calendar.into(),
        })
    }
    pub fn id(&self) -> String {
        format!("{}/{}", self.principal, self.calendar)
    }
    pub fn collection(&self, dav: &Dav) -> Result<Url, ErrorData> {
        dav.url(
            &["caldav", "principal", &self.principal, &self.calendar],
            true,
        )
    }
    pub fn object(&self, dav: &Dav, id: &str) -> Result<Url, ErrorData> {
        dav.url(
            &[
                "caldav",
                "principal",
                &self.principal,
                &self.calendar,
                &format!("{id}.ics"),
            ],
            false,
        )
    }
    /// The object name behind an href, only when it sits directly in this calendar.
    pub fn object_id(&self, dav: &Dav, href: &str) -> Option<String> {
        let url = dav.base().join(href).ok()?;
        let segments = url
            .path_segments()?
            .map(percent_decode)
            .collect::<Option<Vec<_>>>()?;
        match segments.as_slice() {
            [c, p, principal, calendar, file]
                if c == "caldav"
                    && p == "principal"
                    && *principal == self.principal
                    && *calendar == self.calendar =>
            {
                let id = file.strip_suffix(".ics")?;
                is_object_id(id).then(|| id.to_owned())
            }
            _ => None,
        }
    }
    /// A calendar directly under a principal home, from an upstream href.
    pub fn from_href(dav: &Dav, href: &str) -> Option<Self> {
        let url = dav.base().join(href).ok()?;
        let segments = url
            .path_segments()?
            .filter(|s| !s.is_empty())
            .map(percent_decode)
            .collect::<Option<Vec<_>>>()?;
        match segments.as_slice() {
            [c, p, principal, calendar] if c == "caldav" && p == "principal" => {
                Self::parse(&format!("{principal}/{calendar}"))
            }
            _ => None,
        }
    }
}

pub(crate) fn percent_decode(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = segment.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
