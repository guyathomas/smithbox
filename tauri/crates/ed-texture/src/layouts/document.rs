//! A `.layout` file as text that keeps every byte (`LayoutDocument.cs`). The formatting of the games' files can't be made again
//! by a writer for XML, so an element keeps the spaces, quotes and raw values of its attributes. An edit changes only the
//! values it is about, and a new element looks like one beside it.
//!
//! What the layouts use can be read: elements, attributes, text, comments and processing instructions. For anything else
//! [`Document::parse`] fails, and [`Document::simplify`] reads what can only be shown.

use sb_contract::{AppError, Result};

/// Deeper ones aren't layouts.
const DEEPEST: usize = 32;
const BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

#[derive(Debug, Clone, Default)]
pub struct Document {
    pub nodes: Vec<Node>,
    has_bom: bool,
}

#[derive(Debug, Clone)]
pub enum Node {
    /// Between elements: spaces, comments, declarations.
    Text(String),
    Element(Element),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    /// The spaces before it.
    lead: String,
    name: String,
    /// `=`, with the spaces around it.
    equals: String,
    quote: char,
    raw: String,
}

#[derive(Debug, Clone, Default)]
pub struct Element {
    /// Of the project, or 0 for one that isn't in a layout yet.
    pub id: u32,
    pub name: String,
    pub attributes: Vec<Attribute>,
    /// The spaces before `>` or `/>`.
    tail: String,
    is_empty: bool,
    pub children: Vec<Node>,
    /// As it is written, such as `</TextureAtlas>`.
    end: String,
}

/// The spaces that come before an element when it is put into another.
#[derive(Debug, Clone, PartialEq)]
pub enum Lead {
    /// Those of the elements beside it.
    Same,
    /// Those it had before it was taken out, and how many nodes that are no elements came after it. A comment can be one.
    Was(Option<String>, usize),
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let rest = bytes.strip_prefix(BOM);
        let text = std::str::from_utf8(rest.unwrap_or(bytes)).map_err(|error| AppError::invalid(error.to_string()))?;
        let mut parser = Parser { text, at: 0 };
        let (nodes, _) = parser.content(None, 0)?;
        Ok(Self { nodes, has_bom: rest.is_some() })
    }

    /// The sheets and cells of a file that [`parse`](Self::parse) can't read, without everything else in it.
    pub fn simplify(bytes: &[u8]) -> Result<Self> {
        let text = String::from_utf8_lossy(bytes.strip_prefix(BOM).unwrap_or(bytes));
        let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
        let read = roxmltree::Document::parse_with_options(&text, options);
        let read = read.map_err(|error| AppError::invalid(error.to_string()))?;
        let simple = |node: roxmltree::Node| {
            let mut element = Element { name: node.tag_name().name().to_owned(), is_empty: true, ..Element::default() };
            node.attributes().for_each(|attribute| element.set(attribute.name(), attribute.value()));
            element
        };
        let root = read.root_element();
        let mut nodes = Vec::new();
        if root.tag_name().name() == super::ATLAS {
            let cells = root.children().filter(|child| child.tag_name().name() == super::CELL);
            let children = cells.map(|cell| Node::Element(simple(cell))).collect();
            nodes.push(Node::Element(Element { children, is_empty: false, ..simple(root) }));
        }
        Ok(Self { nodes, has_bom: false })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text = String::new();
        self.nodes.iter().for_each(|node| node.write(&mut text));
        let mut bytes = if self.has_bom { BOM.to_vec() } else { Vec::new() };
        bytes.extend(text.as_bytes());
        bytes
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> + Clone {
        elements(&self.nodes)
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.nodes.iter_mut().filter_map(Node::element_mut)
    }

    /// Gives each element one of these ids.
    pub fn number(&mut self, ids: &mut impl Iterator<Item = u32>) {
        self.elements_mut().for_each(|element| element.number(ids));
    }

    /// How many ids it needs.
    pub fn count(&self) -> usize {
        self.elements().map(Element::count).sum()
    }
}

fn elements(nodes: &[Node]) -> impl Iterator<Item = &Element> + Clone {
    nodes.iter().filter_map(|node| match node {
        Node::Element(element) => Some(element),
        Node::Text(_) => None,
    })
}

impl Node {
    fn element_mut(&mut self) -> Option<&mut Element> {
        match self {
            Self::Element(element) => Some(element),
            Self::Text(_) => None,
        }
    }

    fn write(&self, text: &mut String) {
        match self {
            Self::Text(raw) => text.push_str(raw),
            Self::Element(element) => element.write(text),
        }
    }

    /// The text when it is only spaces.
    pub fn spaces(&self) -> Option<&String> {
        match self {
            Self::Text(raw) if raw.chars().all(char::is_whitespace) => Some(raw),
            _ => None,
        }
    }
}

impl Element {
    /// One made here, for a cell when there is no other to look like.
    pub fn new(name: &str, attributes: &[(&str, &str)]) -> Self {
        let mut element = Self { name: name.to_owned(), is_empty: true, ..Self::default() };
        attributes.iter().for_each(|(name, value)| element.set(name, value));
        element
    }

    pub fn get(&self, name: &str) -> Option<String> {
        self.attributes.iter().find(|attribute| attribute.name == name).map(Attribute::value)
    }

    pub fn has(&self, name: &str) -> bool {
        self.attributes.iter().any(|attribute| attribute.name == name)
    }

    /// An attribute that isn't there yet comes after the others, with the spaces of the last one.
    pub fn set(&mut self, name: &str, value: impl AsRef<str>) {
        if let Some(attribute) = self.attributes.iter_mut().find(|attribute| attribute.name == name) {
            return attribute.set(value.as_ref());
        }
        let mut attribute = self.attributes.last().cloned().unwrap_or_else(|| Attribute {
            lead: " ".to_owned(),
            name: String::new(),
            equals: "=".to_owned(),
            quote: '"',
            raw: String::new(),
        });
        if attribute.lead.contains('\n') {
            attribute.lead = " ".to_owned();
        }
        attribute.name = name.to_owned();
        attribute.set(value.as_ref());
        self.attributes.push(attribute);
    }

    pub fn elements(&self) -> impl Iterator<Item = &Self> + Clone {
        elements(&self.children)
    }

    pub fn element_mut(&mut self, id: u32) -> Option<&mut Self> {
        self.children.iter_mut().filter_map(Node::element_mut).find(|element| element.id == id)
    }

    /// The place of a child among all children.
    fn place(&self, id: u32) -> Option<usize> {
        self.children.iter().position(|node| matches!(node, Node::Element(element) if element.id == id))
    }

    /// The spaces right before a child.
    fn lead_of(&self, place: usize) -> Option<&String> {
        self.children[..place].last()?.spaces()
    }

    /// Puts a child in front of another one, or behind the last one of its kind.
    pub fn insert(&mut self, child: Self, before: Option<u32>, lead: Lead) {
        if std::mem::take(&mut self.is_empty) {
            self.end = format!("</{}>", self.name);
        }
        let same = match lead {
            Lead::Was(lead, behind) => return self.put_back(child, before, lead, behind),
            Lead::Same => |found: Option<&String>| found.cloned().unwrap_or_else(|| "\n\t".to_owned()),
        };
        if let Some(place) = before.and_then(|before| self.place(before)) {
            let has_lead = self.lead_of(place).is_some();
            let lead = Node::Text(same(self.lead_of(place)));
            // The other one had no spaces: it gets the same, to stay on a line of its own
            let after = (!has_lead).then(|| lead.clone());
            let at = place - usize::from(has_lead);
            self.children.splice(at..at, [lead, Node::Element(child)].into_iter().chain(after));
            return;
        }
        let (at, lead) = match self.last_place() {
            Some(place) => (place + 1, same(self.lead_of(place))),
            None => (self.before_end(), same(None)),
        };
        self.children.splice(at..at, [Node::Text(lead), Node::Element(child)]);
    }

    fn put_back(&mut self, child: Self, before: Option<u32>, lead: Option<String>, behind: usize) {
        let next = before.and_then(|before| self.place(before)).unwrap_or(self.children.len());
        let last = self.children[..next].iter().rposition(|node| matches!(node, Node::Element(_)));
        let at = next.saturating_sub(behind).max(last.map_or(0, |last| last + 1));
        self.children.splice(at..at, lead.map(Node::Text).into_iter().chain([Node::Element(child)]));
    }

    fn last_place(&self) -> Option<usize> {
        self.children.iter().rposition(|node| matches!(node, Node::Element(_)))
    }

    /// In front of the spaces before the end tag.
    fn before_end(&self) -> usize {
        self.children.len() - usize::from(self.children.last().is_some_and(|node| node.spaces().is_some()))
    }

    /// Takes a child out, with the spaces before it. [`insert`](Self::insert) puts it back with what this gives.
    pub fn remove(&mut self, id: u32) -> Option<(Self, Lead)> {
        let place = self.place(id)?;
        let lead = self.lead_of(place).cloned();
        let behind = self.children[place + 1..].iter().take_while(|node| matches!(node, Node::Text(_))).count();
        let removed = self.children.drain(place - usize::from(lead.is_some())..=place).next_back();
        match removed {
            Some(Node::Element(element)) => Some((element, Lead::Was(lead, behind))),
            _ => None,
        }
    }

    fn number(&mut self, ids: &mut impl Iterator<Item = u32>) {
        self.id = ids.next().unwrap_or_default();
        self.children.iter_mut().filter_map(Node::element_mut).for_each(|child| child.number(ids));
    }

    fn count(&self) -> usize {
        1 + self.elements().map(Self::count).sum::<usize>()
    }

    fn write(&self, text: &mut String) {
        text.push('<');
        text.push_str(&self.name);
        for Attribute { lead, name, equals, quote, raw } in &self.attributes {
            for part in [lead, name, equals] {
                text.push_str(part);
            }
            text.push(*quote);
            text.push_str(raw);
            text.push(*quote);
        }
        text.push_str(&self.tail);
        if self.is_empty {
            text.push_str("/>");
            return;
        }
        text.push('>');
        self.children.iter().for_each(|child| child.write(text));
        text.push_str(&self.end);
    }
}

impl Attribute {
    fn value(&self) -> String {
        if !self.raw.contains('&') {
            return self.raw.clone();
        }
        let entities = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
        entities.iter().fold(self.raw.clone(), |text, (entity, character)| text.replace(entity, character))
    }

    /// Nothing is written differently when it has the value already.
    fn set(&mut self, value: &str) {
        if self.value() == value {
            return;
        }
        let raw = value.replace('&', "&amp;").replace('<', "&lt;");
        self.raw = if self.quote == '"' { raw.replace('"', "&quot;") } else { raw.replace('\'', "&apos;") };
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn error(&self, message: &str) -> AppError {
        AppError::invalid(format!("{message} at {}", self.at))
    }

    /// Everything up to the end of this text, which starts here.
    fn through(&mut self, end: &str) -> Option<&'a str> {
        let length = self.rest().find(end)? + end.len();
        let found = &self.rest()[..length];
        self.at += length;
        Some(found)
    }

    fn while_all(&mut self, is_part: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let found = &rest[..rest.find(|character| !is_part(character)).unwrap_or(rest.len())];
        self.at += found.len();
        found
    }

    /// The nodes until the end tag of the element, and that tag.
    fn content(&mut self, parent: Option<&str>, depth: usize) -> Result<(Vec<Node>, String)> {
        let mut nodes = Vec::new();
        while !self.rest().is_empty() {
            let text = self.while_all(|character| character != '<');
            if !text.is_empty() {
                nodes.push(Node::Text(text.to_owned()));
                continue;
            }
            let rest = self.rest();
            let raw = if rest.starts_with("</") {
                if parent.is_none() {
                    return Err(self.error("Unexpected end tag"));
                }
                let end = self.through(">").ok_or_else(|| self.error("Unclosed end tag"))?;
                return Ok((nodes, end.to_owned()));
            } else if rest.starts_with("<!--") {
                self.through("-->").ok_or_else(|| self.error("Unclosed comment"))?
            } else if rest.starts_with("<?") {
                self.through("?>").ok_or_else(|| self.error("Unclosed processing instruction"))?
            } else if rest.starts_with("<!") || depth == DEEPEST {
                return Err(self.error("Unsupported markup"));
            } else {
                nodes.push(Node::Element(self.element(depth)?));
                continue;
            };
            nodes.push(Node::Text(raw.to_owned()));
        }
        match parent {
            Some(name) => Err(AppError::invalid(format!("Missing end tag of {name}"))),
            None => Ok((nodes, String::new())),
        }
    }

    fn element(&mut self, depth: usize) -> Result<Element> {
        self.at += 1;
        let mut element = Element { name: self.name()?, ..Element::default() };
        loop {
            let spaces = self.while_all(char::is_whitespace);
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.at += 2;
                return Ok(Element { tail: spaces.to_owned(), is_empty: true, ..element });
            }
            if rest.starts_with('>') {
                self.at += 1;
                element.tail = spaces.to_owned();
                (element.children, element.end) = self.content(Some(&element.name), depth + 1)?;
                return Ok(element);
            }
            if rest.is_empty() {
                return Err(self.error(&format!("Unclosed tag {}", element.name)));
            }
            if spaces.is_empty() {
                return Err(self.error("Expected whitespace before an attribute"));
            }
            element.attributes.push(self.attribute(spaces)?);
        }
    }

    fn attribute(&mut self, lead: &str) -> Result<Attribute> {
        let name = self.name()?;
        let start = self.at;
        self.while_all(char::is_whitespace);
        if !self.rest().starts_with('=') {
            return Err(self.error(&format!("Expected = after {name}")));
        }
        self.at += 1;
        self.while_all(char::is_whitespace);
        let equals = self.text[start..self.at].to_owned();
        let quote = self.rest().chars().next().filter(|quote| matches!(quote, '"' | '\''));
        let quote = quote.ok_or_else(|| self.error(&format!("Expected a quote for {name}")))?;
        self.at += 1;
        let raw = self.while_all(|character| character != quote).to_owned();
        if self.rest().is_empty() {
            return Err(self.error(&format!("Unclosed value of {name}")));
        }
        self.at += 1;
        Ok(Attribute { lead: lead.to_owned(), name, equals, quote, raw })
    }

    fn name(&mut self) -> Result<String> {
        let is_part = |character: char| character.is_alphanumeric() || matches!(character, '_' | ':' | '-' | '.');
        match self.while_all(is_part) {
            "" => Err(self.error("Expected a name")),
            name => Ok(name.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: &str = "<TextureAtlas imagePath=\"W:\\a.tif\">\n\t<SubTexture name=\"a.png\" x=\"0\"  y='1'/>\n\t\
        <SubTexture name=\"b&amp;c.png\"/>\n</TextureAtlas>\r\n";

    fn read(text: &str) -> Document {
        let mut document = Document::parse(text.as_bytes()).unwrap();
        document.number(&mut (1..));
        document
    }

    fn text(document: &Document) -> String {
        String::from_utf8(document.to_bytes()).unwrap()
    }

    #[test]
    fn every_byte_stays() {
        for file in [LAYOUT, "", "\u{feff}<?xml version='1.0' ?>\n<a b = '1' ><!-- <c> --></a >", "<a>\u{e9}<b /></a>"]
        {
            assert_eq!(text(&Document::parse(file.as_bytes()).unwrap()), file);
        }
        for file in
            ["<a", "<a>", "</a>", "<a b>", "<a b=1/>", "<a b='1/>", "<a b='1'c='2'/>", "<!DOCTYPE a><a/>", "< a/>"]
        {
            assert!(Document::parse(file.as_bytes()).is_err(), "{file}");
        }
        assert!(Document::parse("<a>".repeat(100_000).as_bytes()).is_err());
    }

    #[test]
    fn an_edit_changes_only_its_value() {
        let mut document = read(LAYOUT);
        let atlas = document.elements_mut().next().unwrap();
        let cell = atlas.children[1].element_mut().unwrap();
        cell.set("x", "7");
        cell.set("y", "1");
        cell.set("half", "\"<&>\"'");
        assert_eq!(cell.get("half").unwrap(), "\"<&>\"'");
        assert_eq!(atlas.elements().nth(1).unwrap().get("name").unwrap(), "b&c.png");
        let expected = LAYOUT.replace("x=\"0\"  y='1'/", "x=\"7\"  y='1'  half='\"&lt;&amp;>\"&apos;'/");
        assert_eq!(text(&document), expected);
    }

    #[test]
    fn what_is_taken_out_goes_back_to_its_place() {
        for id in [2, 3] {
            let mut document = read(LAYOUT);
            let atlas = document.elements_mut().next().unwrap();
            let (cell, lead) = atlas.remove(id).unwrap();
            assert_eq!(lead, Lead::Was(Some("\n\t".to_owned()), 1));
            atlas.insert(cell, (id == 2).then_some(3), lead);
            assert_eq!(text(&document), LAYOUT);
        }
        // The only one, on the same line as its atlas
        let one = "<TextureAtlas><SubTexture/>\n</TextureAtlas>";
        let mut document = read(one);
        let atlas = document.elements_mut().next().unwrap();
        let (cell, lead) = atlas.remove(2).unwrap();
        atlas.insert(cell, None, lead);
        assert_eq!(text(&document), one);
    }

    #[test]
    fn a_new_one_is_on_a_line_of_its_own() {
        let insert = |file: &str, before| {
            let mut document = read(file);
            document.elements_mut().next().unwrap().insert(Element::new("N", &[("x", "1")]), before, Lead::Same);
            text(&document)
        };
        assert_eq!(insert("<a>\n  <b/>\n</a>", None), "<a>\n  <b/>\n  <N x=\"1\"/>\n</a>");
        assert_eq!(insert("<a>\n  <b/>\n</a>", Some(2)), "<a>\n  <N x=\"1\"/>\n  <b/>\n</a>");
        assert_eq!(insert("<a><b/></a>", Some(2)), "<a>\n\t<N x=\"1\"/>\n\t<b/></a>");
        assert_eq!(insert("<a>\n</a>", None), "<a>\n\t<N x=\"1\"/>\n</a>");
    }

    #[test]
    fn what_cannot_be_kept_can_still_be_shown() {
        let file = "<!DOCTYPE a><TextureAtlas imagePath='x.tif'><Other/><SubTexture name='a'/></TextureAtlas>";
        let document = Document::simplify(file.as_bytes()).unwrap();
        let atlas = document.elements().next().unwrap();
        assert_eq!(atlas.get("imagePath").unwrap(), "x.tif");
        assert_eq!(atlas.elements().map(|cell| cell.get("name").unwrap()).collect::<Vec<_>>(), ["a"]);
        assert!(Document::simplify(b"<a").is_err());
    }
}
