//! RFC 5545 content lines: unfolding, parameters, TEXT escaping and folding on output.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Property {
    pub name: String,
    /// Parameter values as written, quotes included, so multi-valued lists survive a rewrite.
    pub params: Vec<(String, String)>,
    pub value: String,
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Property {
    pub fn new(name: &str, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            params: Vec::new(),
            value: value.into(),
        }
    }
    pub fn text(name: &str, value: &str) -> Self {
        Self::new(name, escape(value))
    }
    pub fn with_param(mut self, name: &str, value: &str) -> Self {
        let value = value.replace(['"', '\r', '\n'], "");
        let raw = match value.contains([';', ':', ',']) {
            true => format!("\"{value}\""),
            false => value,
        };
        self.params.push((name.into(), raw));
        self
    }
    /// A single parameter value without its quotes.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| {
                v.strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .unwrap_or(v)
            })
    }
    /// The value as TEXT, unescaped.
    pub fn as_text(&self) -> String {
        let mut out = String::with_capacity(self.value.len());
        let mut chars = self.value.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    }

    /// Parses one unfolded line; quoted parameter values may hold `;`, `:` and `,`.
    pub fn parse(line: &str) -> Option<Self> {
        let mut parts = Vec::new();
        let mut quoted = false;
        let mut start = 0;
        let mut colon = None;
        for (i, c) in line.char_indices() {
            match c {
                '"' => quoted = !quoted,
                ';' if !quoted => {
                    parts.push(&line[start..i]);
                    start = i + 1;
                }
                ':' if !quoted => {
                    parts.push(&line[start..i]);
                    colon = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let colon = colon?;
        let mut parts = parts.into_iter();
        let name = parts.next()?.to_ascii_uppercase();
        if !is_name(&name) {
            return None;
        }
        let mut params = Vec::new();
        for part in parts {
            let (key, value) = part.split_once('=')?;
            if !is_name(key) {
                return None;
            }
            params.push((key.to_ascii_uppercase(), value.to_owned()));
        }
        Some(Self {
            name,
            params,
            value: line[colon + 1..].to_owned(),
        })
    }

    /// Writes the line folded at 75 octets on character boundaries, CRLF terminated.
    pub fn write(&self, out: &mut String) {
        let mut line = self.name.clone();
        for (key, value) in &self.params {
            line.push_str(&format!(";{key}={value}"));
        }
        line.push(':');
        line.push_str(&self.value);
        let mut width = 0;
        for c in line.chars() {
            if width + c.len_utf8() > 75 {
                out.push_str("\r\n ");
                width = 1;
            }
            out.push(c);
            width += c.len_utf8();
        }
        out.push_str("\r\n");
    }
}

/// Escapes TEXT; control characters other than newline are dropped.
pub(crate) fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Joins folded lines; accepts CRLF or bare LF.
pub(crate) fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        match (raw.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ if raw.is_empty() => {}
            _ => lines.push(raw.to_owned()),
        }
    }
    lines
}
