use super::lines::{Property, unfold};

const MAX_DEPTH: usize = 8;

/// A parsed component; properties and sub-components keep their order for faithful rewrites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Component {
    pub name: String,
    pub props: Vec<Property>,
    pub children: Vec<Component>,
}

impl Component {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            props: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Parses exactly one VCALENDAR; anything malformed is refused rather than guessed.
    pub fn parse_calendar(text: &str) -> Option<Self> {
        let mut stack: Vec<Component> = Vec::new();
        let mut done = None;
        for line in unfold(text) {
            if done.is_some() {
                return None;
            }
            let prop = Property::parse(&line)?;
            match prop.name.as_str() {
                "BEGIN" => {
                    if stack.len() >= MAX_DEPTH {
                        return None;
                    }
                    stack.push(Component::new(&prop.value.to_ascii_uppercase()));
                }
                "END" => {
                    let item = stack.pop()?;
                    if !item.name.eq_ignore_ascii_case(&prop.value) {
                        return None;
                    }
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(item),
                        None => done = Some(item),
                    }
                }
                _ => stack.last_mut()?.props.push(prop),
            }
        }
        done.filter(|c| c.name == "VCALENDAR")
    }

    pub fn get(&self, name: &str) -> Option<&Property> {
        self.props.iter().find(|p| p.name == name)
    }
    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(Property::as_text)
    }
    pub fn is_present(&self, name: &str) -> bool {
        self.get(name).is_some()
    }
    /// Replaces every occurrence of the property, keeping the first one's position.
    pub fn set(&mut self, prop: Property) {
        match self.props.iter().position(|p| p.name == prop.name) {
            Some(at) => {
                let name = prop.name.clone();
                self.props[at] = prop;
                let mut seen = false;
                self.props.retain(|p| {
                    if p.name != name {
                        return true;
                    }
                    let keep = !seen;
                    seen = true;
                    keep
                });
            }
            None => self.props.push(prop),
        }
    }
    pub fn remove(&mut self, name: &str) {
        self.props.retain(|p| p.name != name);
    }
    pub fn items<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Component> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
    /// The series master: the item without RECURRENCE-ID.
    pub fn master_mut(&mut self, name: &str) -> Option<&mut Component> {
        self.children
            .iter_mut()
            .find(|c| c.name == name && !c.is_present("RECURRENCE-ID"))
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }
    fn write(&self, out: &mut String) {
        Property::new("BEGIN", self.name.as_str()).write(out);
        for prop in &self.props {
            prop.write(out);
        }
        for child in &self.children {
            child.write(out);
        }
        Property::new("END", self.name.as_str()).write(out);
    }
}
