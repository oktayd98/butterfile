//! The answers of S3 are small XML documents. Their attributes and namespaces mean nothing here.

use quick_xml::{Reader, events::Event};

use crate::{Error, Result};

#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    text: String,
    children: Vec<Node>,
}

impl Node {
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.all(name).next()
    }

    pub fn all(&self, name: &str) -> impl Iterator<Item = &Node> {
        self.children.iter().filter(move |node| node.name == name)
    }

    /// Empty if there is no such child.
    pub fn text_of(&self, name: &str) -> &str {
        self.child(name).map(|node| node.text.as_str()).unwrap_or_default()
    }
}

pub fn parse(text: &str) -> Result<Node> {
    let broken = || Error::S3("the answer of the service could not be read".into());
    let named = |name: &str| Node { name: name.to_owned(), ..Node::default() };
    let mut reader = Reader::from_str(text);
    let mut open = vec![Node::default()];
    loop {
        match reader.read_event().map_err(|_| broken())? {
            Event::Start(tag) => open.push(named(tag.local_name().as_ref())),
            Event::Empty(tag) => open.last_mut().unwrap().children.push(named(tag.local_name().as_ref())),
            Event::End(_) => {
                let node = open.pop().unwrap();
                open.last_mut().ok_or_else(broken)?.children.push(node);
            }
            Event::Text(part) => open.last_mut().unwrap().text.push_str(&part),
            Event::CData(part) => open.last_mut().unwrap().text.push_str(&part),
            Event::GeneralRef(part) => {
                let character = match part.resolve_char_ref().map_err(|_| broken())? {
                    Some(character) => character,
                    None => match &*part {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err(broken()),
                    },
                };
                open.last_mut().unwrap().text.push(character);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut root = open.pop().filter(|_| open.is_empty()).ok_or_else(broken)?;
    root.children.pop().ok_or_else(broken)
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_with_special_characters() {
        let node = parse(
            "<?xml version=\"1.0\"?>\n<R xmlns=\"x\"><Key>a &amp; b&#39;s &lt;1&gt;</Key><Key>ç</Key><Empty/></R>",
        )
        .unwrap();
        let keys: Vec<_> = node.all("Key").map(|key| key.text.as_str()).collect();
        assert_eq!((node.name.as_str(), keys), ("R", vec!["a & b's <1>", "ç"]));
        assert_eq!((node.text_of("Empty"), node.text_of("Missing")), ("", ""));
        assert!(parse("<R><Key></R>").is_err());
        assert!(parse("").is_err());
    }
}
