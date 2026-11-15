//! Just enough XML to read what speakers send.
//!
//! Speaker responses are small, machine-generated and regular, so scanning
//! for the handful of elements and attributes needed is simpler and more
//! forgiving than building a document tree.

/// Replaces the five predefined XML entities with the characters they stand for.
pub fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        // Last, so "&amp;lt;" becomes "&lt;" and not "<".
        .replace("&amp;", "&")
}

/// Escapes text for use as an element's content or an attribute's value.
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The value of an attribute in the text of one opening tag.
pub fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

/// The raw text between the first `<name …>` and its `</name>`.
pub fn element<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let mut from = 0;
    loop {
        let start = from + xml[from..].find(&open)?;
        let after = &xml[start + open.len()..];
        // "<res" must not match "<resMD": the name has to end here.
        match after.chars().next()? {
            '>' | ' ' | '/' => {}
            _ => {
                from = start + open.len();
                continue;
            }
        }
        let tag_end = after.find('>')?;
        if after[..tag_end].ends_with('/') {
            return Some("");
        }
        let body = &after[tag_end + 1..];
        let end = body.find(&format!("</{name}>"))?;
        return Some(&body[..end]);
    }
}

/// Each `<name …>…</name>` block in turn, opening tag included.
pub fn blocks<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let open = format!("<{name} ");
    let close = format!("</{name}>");
    let mut rest = xml;
    std::iter::from_fn(move || {
        let start = rest.find(&open)?;
        let end = start + rest[start..].find(&close)? + close.len();
        let block = &rest[start..end];
        rest = &rest[end..];
        Some(block)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_are_unescaped_once() {
        assert_eq!(unescape("Tom &amp; Jerry&apos;s"), "Tom & Jerry's");
        assert_eq!(unescape("&lt;a b=&quot;c&quot;&gt;"), "<a b=\"c\">");
        // A doubly-escaped value comes back singly-escaped, not fully.
        assert_eq!(unescape("&amp;lt;"), "&lt;");
        assert_eq!(unescape("plain"), "plain");
    }

    #[test]
    fn escaping_undoes_unescaping() {
        let text = r#"<a b="Tom & Jerry's">"#;
        assert_eq!(unescape(&escape(text)), text);
        assert!(!escape(text).contains(['<', '>', '"', '\'']));
    }

    #[test]
    fn attributes_are_matched_by_whole_name() {
        let tag = r#"Member UUID="A" ZoneName="Kitchen" Name="other""#;
        assert_eq!(attribute(tag, "UUID"), Some("A"));
        assert_eq!(attribute(tag, "Name"), Some("other"));
        assert_eq!(attribute(tag, "Missing"), None);
    }

    #[test]
    fn elements_are_matched_by_whole_name() {
        let xml = r#"<item><r:resMD>meta</r:resMD><res protocolInfo="x">uri</res><e/></item>"#;
        assert_eq!(element(xml, "res"), Some("uri"));
        assert_eq!(element(xml, "r:resMD"), Some("meta"));
        assert_eq!(element(xml, "e"), Some(""));
        assert_eq!(element(xml, "missing"), None);
    }

    #[test]
    fn blocks_are_returned_in_order() {
        let xml = r#"<l><item id="1"><t>a</t></item><item id="2"><t>b</t></item></l>"#;
        let ids: Vec<_> = blocks(xml, "item")
            .map(|block| attribute(block, "id"))
            .collect();
        assert_eq!(ids, [Some("1"), Some("2")]);
    }
}
