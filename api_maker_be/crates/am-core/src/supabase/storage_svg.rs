//! An SVG which Storage gives as a picture (`/render/image`), without what runs in it : its scripts, what its events call, its links to
//! anything but a page or a place in itself. The rules are the ones of imgproxy, which makes the pictures of Supabase's Storage.

/// What an element of an SVG is not kept with : these, whatever is in them.
const GOES: [&str; 3] = ["script", "iframe", "form"];

/// A name without its namespace (`xlink:href` : `href`).
fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// An attribute of a tag.
struct Attribute<'a> {
    /// As it is written, with the blank before it.
    whole: &'a str,
    name: &'a str,
    value: &'a str,
}

/// The beginning of an element.
struct Tag<'a> {
    name: &'a str,
    attributes: Vec<Attribute<'a>>,
    /// What stands behind the last attribute : `>`, or `/>` where nothing is in it.
    end: &'a str,
    /// How many bytes it has.
    length: usize,
}

/// The tag a text begins with. None where its `<` opens nothing.
fn tag_of(text: &str) -> Option<Tag<'_>> {
    let begins = |letter: char| letter.is_alphabetic() || letter == '_' || letter == ':';
    let ends = |letter: char| letter.is_whitespace() || matches!(letter, '/' | '>' | '=');
    let inside = text.strip_prefix('<').filter(|inside| inside.starts_with(begins))?;
    let name = &inside[..inside.find(ends).unwrap_or(inside.len())];
    let mut attributes = Vec::new();
    let mut at = 1 + name.len();
    loop {
        let rest = &text[at..];
        let blank = rest.len() - rest.trim_start().len();
        let after = &rest[blank..];
        let end = if after.starts_with('>') {
            1
        } else if after.starts_with("/>") {
            2
        } else if after.is_empty() {
            0
        } else {
            let length = attribute_length(after);
            let whole = &rest[..blank + length];
            let (name, value) = after[..length].split_once('=').unwrap_or((&after[..length], ""));
            let value = value.trim();
            let value = ['"', '\'']
                .iter()
                .find_map(|quote| value.strip_prefix(*quote).map(|value| value.strip_suffix(*quote).unwrap_or(value)))
                .unwrap_or(value);
            attributes.push(Attribute { whole, name: name.trim(), value });
            at += blank + length;
            continue;
        };
        return Some(Tag { name, attributes, end: &rest[..blank + end], length: at + blank + end });
    }
}

/// How many bytes the attribute has which a text begins with : its name, and its value when it has one.
fn attribute_length(text: &str) -> usize {
    let first = text.chars().next().map_or(0, char::len_utf8);
    let ends = |letter: char| letter.is_whitespace() || matches!(letter, '/' | '>' | '=');
    let name = first + text[first..].find(ends).unwrap_or(text.len() - first);
    let after = text[name..].trim_start();
    let Some(value) = after.strip_prefix('=') else { return name };
    let trimmed = value.trim_start();
    let at = text.len() - trimmed.len();
    at + match trimmed.chars().next() {
        Some(quote @ ('"' | '\'')) => trimmed[1..].find(quote).map_or(trimmed.len(), |end| end + 2),
        _ => trimmed.find(|letter: char| letter.is_whitespace() || letter == '>').unwrap_or(trimmed.len()),
    }
}

/// The address an attribute holds, as a browser reads it : its letters which are written as numbers or names, without the line ends in
/// it and the blanks around it.
fn address_of(value: &str) -> String {
    let mut read = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        read.push_str(&rest[..at]);
        rest = &rest[at..];
        let letter = rest.find(';').and_then(|end| Some((letter_of(&rest[1..end])?, end + 1)));
        let (letter, length) = letter.unwrap_or(('&', 1));
        read.push(letter);
        rest = &rest[length..];
    }
    read.push_str(rest);
    read.retain(|letter| !matches!(letter, '\t' | '\n' | '\r'));
    read.trim_matches(|letter: char| letter <= ' ').to_owned()
}

/// The letter a reference stands for : `#106`, `#x6a`, `amp`.
fn letter_of(reference: &str) -> Option<char> {
    if let Some(number) = reference.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        return char::from_u32(hex.map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16)).ok()?);
    }
    Some(match reference {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "colon" => ':',
        "Tab" => '\t',
        "NewLine" => '\n',
        _ => return None,
    })
}

/// Whether an address may stay on an element : a place in the SVG, a file beside it, or a page of these schemes.
fn may_link(element: &str, value: &str) -> bool {
    let address = address_of(value);
    if address.is_empty() || address.starts_with('#') {
        return true;
    }
    if element.eq_ignore_ascii_case("use") {
        return false;
    }
    let is_of_a_scheme = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '.' | '-');
    match address.split_once(':') {
        Some((scheme, _))
            if scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
                && scheme.chars().all(is_of_a_scheme) =>
        {
            let scheme = scheme.to_ascii_lowercase();
            matches!(scheme.as_str(), "http" | "https") || (scheme == "data" && element.eq_ignore_ascii_case("image"))
        }
        _ => true,
    }
}

/// Whether an element goes, with what is in it : a script, a page or a form in the picture, and an animation which changes a link.
fn goes(tag: &Tag<'_>) -> bool {
    let name = local(tag.name);
    if GOES.iter().any(|gone| name.eq_ignore_ascii_case(gone)) {
        return true;
    }
    let changes_a_link = |attribute: &Attribute<'_>| {
        let target = local(attribute.value.trim());
        attribute.name == "attributeName" && (target.eq_ignore_ascii_case("href") || target.eq_ignore_ascii_case("src"))
    };
    (name.eq_ignore_ascii_case("animate") || name.eq_ignore_ascii_case("set"))
        && tag.attributes.iter().any(changes_a_link)
}

fn stays(tag: &Tag<'_>, attribute: &Attribute<'_>) -> bool {
    let name = local(attribute.name);
    let is_of_an_event = name.get(..2).is_some_and(|begins| begins.eq_ignore_ascii_case("on"));
    !is_of_an_event && (!name.eq_ignore_ascii_case("href") || may_link(local(tag.name), attribute.value))
}

/// A text without its `<!DOCTYPE …>`, and with the texts it declares (`<!ENTITY name "text">`) where they are named. A text in
/// another one is not read : a few of them can say more letters than a computer holds.
fn without_doctype(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let Some(begins) = lower.find("<!doctype") else { return text.to_owned() };
    // (It ends at the first `>` behind its list, or the first one of all where it has none.)
    let inside = &text[begins..];
    let list = inside.find('[').filter(|open| inside.find('>').is_none_or(|end| *open < end));
    let ends = match list {
        Some(open) => inside[open..].find("]").and_then(|close| {
            let at = open + close;
            inside[at..].find('>').map(|end| at + end + 1)
        }),
        None => inside.find('>').map(|end| end + 1),
    };
    let ends = begins + ends.unwrap_or(inside.len());
    let mut declared: Vec<(&str, &str)> = Vec::new();
    for said in text[begins..ends].split("<!ENTITY").skip(1) {
        let said = said.trim_start();
        let Some((name, rest)) = said.split_once(char::is_whitespace) else { continue };
        let rest = rest.trim_start();
        let Some(quote @ ('"' | '\'')) = rest.chars().next() else { continue };
        if let Some(end) = rest[1..].find(quote) {
            declared.push((name, &rest[1..=end]));
        }
    }
    let mut whole = text[..begins].to_owned();
    let mut rest = &text[ends..];
    while let Some(at) = rest.find('&') {
        whole.push_str(&rest[..at]);
        rest = &rest[at..];
        let named = rest.find(';').and_then(|end| {
            let (_, value) = declared.iter().find(|(name, _)| *name == &rest[1..end])?;
            Some((*value, end + 1))
        });
        let (value, length) = named.unwrap_or(("&", 1));
        whole.push_str(value);
        rest = &rest[length..];
    }
    whole + rest
}

/// How many bytes a part has which is no tag : a comment, a text as it is, an instruction.
fn part_length(text: &str) -> Option<usize> {
    [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>"), ("<!", ">")].into_iter().find_map(|(begins, ends)| {
        let inside = text.strip_prefix(begins)?;
        Some(inside.find(ends).map_or(text.len(), |at| begins.len() + at + ends.len()))
    })
}

/// An SVG without what runs in it.
pub(super) fn cleaned(svg: &str) -> String {
    let text = without_doctype(svg);
    let mut kept = String::with_capacity(text.len());
    let mut at = 0;
    // How deep the place is in an element which goes.
    let mut gone = 0_usize;
    while at < text.len() {
        let rest = &text[at..];
        let length = if !rest.starts_with('<') {
            rest.find('<').unwrap_or(rest.len())
        } else if let Some(length) = part_length(rest) {
            length
        } else if rest.starts_with("</") {
            let length = rest.find('>').map_or(rest.len(), |end| end + 1);
            if gone > 0 {
                gone -= 1;
                at += length;
                continue;
            }
            length
        } else if let Some(tag) = tag_of(rest) {
            let opens = usize::from(!tag.end.trim_start().starts_with('/'));
            if gone > 0 || goes(&tag) {
                gone += opens;
            } else {
                kept.push('<');
                kept.push_str(tag.name);
                tag.attributes.iter().filter(|one| stays(&tag, one)).for_each(|one| kept.push_str(one.whole));
                kept.push_str(tag.end);
            }
            at += tag.length;
            continue;
        } else {
            1
        };
        if gone == 0 {
            kept.push_str(&rest[..length]);
        }
        at += length;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::cleaned;

    #[test]
    fn a_picture_stays_as_it_is() {
        for svg in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"48\"><rect width=\"32\"/></svg>",
            "<?xml version=\"1.0\"?>\n<!-- a <script> in words -->\n<svg\n  width='1'\n  height = \"2\" >a &amp; b &lt; c</svg>\n",
            "<svg><style><![CDATA[ a > b { } <script> ]]></style><a href=\"https://a.test/?a=1&amp;b=2\"><text>x</text></a></svg>",
            "<svg><use xlink:href=\"#one\"/><image href=\"data:image/png;base64,AA==\"/><a href=\"b.html\"/><a href=\"//a.test\"/></svg>",
            "<svg><set attributeName=\"opacity\" to=\"0\"/><g data-on=\"1\"/></svg>",
            "",
            "no picture < at all",
        ] {
            assert_eq!(cleaned(svg), svg);
        }
    }

    #[test]
    fn what_runs_in_it_goes() {
        for (svg, kept) in [
            ("<svg><script>if (a &lt; b) { <b>x</b> }</script><g/></svg>", "<svg><g/></svg>"),
            ("<svg><script src=\"a.js\"/><g/></svg>", "<svg><g/></svg>"),
            ("<svg><SCRIPT><script></script></SCRIPT><svg:script>a</svg:script></svg>", "<svg></svg>"),
            (
                "<svg><foreignObject><iframe src=\"x\">a</iframe><form><input/></form></foreignObject></svg>",
                "<svg><foreignObject></foreignObject></svg>",
            ),
            (
                "<svg onload=\"a()\" width=\"1\"><rect OnClick='b(\">\")' fill=\"red\" x:onfoo=c /></svg>",
                "<svg width=\"1\"><rect fill=\"red\" /></svg>",
            ),
            (
                "<svg><a href=\"javascript:a()\">x</a><a xlink:href=\" JavaScript:a()\"/></svg>",
                "<svg><a>x</a><a/></svg>",
            ),
            (
                "<svg><a href=\"java&#9;script:a()\"/><a href=\"&#x6A;avascript&colon;a()\"/></svg>",
                "<svg><a/><a/></svg>",
            ),
            (
                "<svg><a href=\"data:text/html,x\"/><use href=\"other.svg#a\"/><image href=\"file:///a\"/></svg>",
                "<svg><a/><use/><image/></svg>",
            ),
            (
                "<svg><a href=\"#\"><animate attributeName=\" xlink:HREF \" to=\"javascript:a()\"/>x</a></svg>",
                "<svg><a href=\"#\">x</a></svg>",
            ),
            (
                "<svg><a href=\"#\"><set attributeName='href' to='javascript:a()'>y</set>x</a></svg>",
                "<svg><a href=\"#\">x</a></svg>",
            ),
        ] {
            assert_eq!(cleaned(svg), kept, "{svg}");
        }
    }

    /// The texts a document declares are written where they are named, once : they can hide a script.
    #[test]
    fn declared_texts_are_read() {
        for (svg, kept) in [
            ("<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"a.dtd\"><svg/>", "<svg/>"),
            (
                "<!DOCTYPE svg [<!ENTITY ns \"http://www.w3.org/2000/svg\">]>\n<svg xmlns=\"&ns;\"/>",
                "\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            ),
            ("<!DOCTYPE svg [<!ENTITY j \"javascript:a()\">]><svg><a href=\"&j;\"/></svg>", "<svg><a/></svg>"),
            ("<!DOCTYPE svg [<!ENTITY s '<script>a()</script>'>]><svg>&s;</svg>", "<svg></svg>"),
            (
                "<!DOCTYPE svg [<!ENTITY a \"javascript:\"><!ENTITY b \"&a;a()\">]><svg><a id=\"&b;\"/></svg>",
                "<svg><a id=\"&a;a()\"/></svg>",
            ),
        ] {
            assert_eq!(cleaned(svg), kept, "{svg}");
        }
        let mut laughs = "<!DOCTYPE svg [<!ENTITY l0 \"lol\">".to_owned();
        for nr in 1..9 {
            laughs += &format!("<!ENTITY l{nr} \"{}\">", format!("&l{};", nr - 1).repeat(10));
        }
        assert!(cleaned(&(laughs + "]><svg>&l8;</svg>")).len() < 100);
    }

    /// Whatever is cut or broken : it ends, and gives no script.
    #[test]
    fn a_broken_one_ends_too() {
        let whole = "<!DOCTYPE svg [<!ENTITY a \"b\">]><svg onload='é' a=\"1\"><script>x</script><a href = 'javascript:1'>é&a;</a><!-- c --></svg>";
        for end in (0..whole.len()).filter(|end| whole.is_char_boundary(*end)) {
            let kept = cleaned(&whole[..end]);
            assert!(!kept.contains("<script") && !kept.contains("onload"), "{end} : {kept}");
        }
    }
}
