use mcp_backend_shared::errors::tool_internal;
use rmcp::ErrorData;
use roxmltree::{Document, Node};

const DAV: &str = "DAV:";
const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";

/// The properties a 207 response reported with status 200 for one href.
#[derive(Default, Debug)]
pub(crate) struct Entry {
    pub href: String,
    pub displayname: Option<String>,
    pub resource_types: Vec<String>,
    pub components: Vec<String>,
    pub privileges: Vec<String>,
    pub homes: Vec<String>,
    pub etag: Option<String>,
    pub data: Option<String>,
}

impl Entry {
    pub fn is_writable(&self) -> bool {
        self.privileges
            .iter()
            .any(|p| matches!(p.as_str(), "all" | "write" | "write-content"))
    }
}

fn is_element(node: &Node, ns: &str, name: &str) -> bool {
    node.is_element() && node.tag_name().namespace() == Some(ns) && node.tag_name().name() == name
}
fn children<'a, 'i>(
    node: Node<'a, 'i>,
    ns: &'a str,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |n| is_element(n, ns, name))
}
fn text(node: Node) -> String {
    node.text().unwrap_or_default().trim().to_owned()
}

/// roxmltree refuses DTDs by default, so entity expansion cannot amplify a response.
pub(crate) fn parse(body: &str) -> Result<Vec<Entry>, ErrorData> {
    let doc = Document::parse(body).map_err(|_| tool_internal("Rustical returned invalid XML"))?;
    let root = doc.root_element();
    if !is_element(&root, DAV, "multistatus") {
        return Err(tool_internal(
            "Rustical returned an unexpected DAV response",
        ));
    }
    let mut out = Vec::new();
    for response in children(root, DAV, "response") {
        let mut entry = Entry {
            href: children(response, DAV, "href")
                .next()
                .map(text)
                .unwrap_or_default(),
            ..Default::default()
        };
        for propstat in children(response, DAV, "propstat") {
            let ok = children(propstat, DAV, "status")
                .next()
                .is_some_and(|s| text(s).contains(" 200 "));
            if !ok {
                continue;
            }
            for prop in children(propstat, DAV, "prop").flat_map(|p| p.children()) {
                read_prop(&mut entry, prop);
            }
        }
        out.push(entry);
    }
    Ok(out)
}

fn read_prop(entry: &mut Entry, prop: Node) {
    let names = |node: Node| {
        node.children()
            .filter(Node::is_element)
            .map(|n| n.tag_name().name().to_owned())
            .collect::<Vec<_>>()
    };
    if is_element(&prop, DAV, "displayname") {
        entry.displayname = Some(text(prop)).filter(|t| !t.is_empty());
    } else if is_element(&prop, DAV, "resourcetype") {
        entry.resource_types = names(prop);
    } else if is_element(&prop, CALDAV, "supported-calendar-component-set") {
        entry.components = children(prop, CALDAV, "comp")
            .filter_map(|c| c.attribute("name").map(str::to_ascii_uppercase))
            .collect();
    } else if is_element(&prop, DAV, "current-user-privilege-set") {
        entry.privileges = children(prop, DAV, "privilege").flat_map(names).collect();
    } else if is_element(&prop, CALDAV, "calendar-home-set") {
        entry.homes = children(prop, DAV, "href").map(text).collect();
    } else if is_element(&prop, DAV, "getetag") {
        entry.etag = Some(text(prop));
    } else if is_element(&prop, CALDAV, "calendar-data") {
        entry.data = prop.text().map(str::to_owned);
    }
}
