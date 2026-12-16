//! The little XML S3 answers with : the lists of objects, the id of an upload in parts, its end, and the errors.
//! Each is a flat document of elements without attributes which matter, read by the names of its elements : no
//! library of XML is needed for it. What is written is the one body S3 is sent in XML (the end of an upload in parts).

/// The texts of every element `<name>…</name>` of `xml`, in their order, as they are written (entities kept).
fn raw_elements<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    let close = format!("</{name}>");
    let mut rest = xml;
    while let Some(at) = rest.find(&format!("<{name}")) {
        let after = &rest[at + name.len() + 1..];
        // `<Key>` or `<Key xmlns="…">`, not `<KeyCount>`.
        let Some(first) = after.chars().next() else { break };
        if first != '>' && !first.is_whitespace() && first != '/' {
            rest = after;
            continue;
        }
        let Some(open_end) = after.find('>') else { break };
        if after[..open_end].ends_with('/') {
            // `<Prefix/>` : an element without text.
            found.push("");
            rest = &after[open_end + 1..];
            continue;
        }
        let inside = &after[open_end + 1..];
        let Some(end) = inside.find(&close) else { break };
        found.push(&inside[..end]);
        rest = &inside[end + close.len()..];
    }
    found
}

/// The texts of every element `<name>…</name>` of `xml`, decoded.
#[must_use]
pub fn texts(xml: &str, name: &str) -> Vec<String> {
    raw_elements(xml, name).into_iter().map(decode).collect()
}

/// The text of the first element `<name>…</name>` of `xml`, decoded.
#[must_use]
pub fn text(xml: &str, name: &str) -> Option<String> {
    raw_elements(xml, name).into_iter().next().map(decode)
}

/// The insides of every element `<name>…</name>` of `xml`, as they are written : the blocks of a list.
#[must_use]
pub fn blocks<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    raw_elements(xml, name)
}

/// A text of XML as it reads : its entities (`&amp;`, `&#38;`, `&#x26;`) and its `CDATA` as what they stand for.
#[must_use]
pub fn decode(text: &str) -> String {
    if let Some(inside) = text.trim().strip_prefix("<![CDATA[").and_then(|rest| rest.strip_suffix("]]>")) {
        return inside.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(end) = after.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .map_or_else(
                    || entity.strip_prefix('#').and_then(|digits| digits.parse().ok()),
                    |hex| u32::from_str_radix(hex, 16).ok(),
                )
                .and_then(char::from_u32),
        };
        match decoded {
            Some(letter) => {
                out.push(letter);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A text written into XML : `&`, `<`, `>`, `"` and `'` as entities.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// An error S3 answered (`<Error><Code>…</Code><Message>…</Message></Error>`) : its code and its message. `None`
/// when the body is no such error.
#[must_use]
pub fn error_of(xml: &str) -> Option<(String, String)> {
    let inside = blocks(xml, "Error").into_iter().next()?;
    let code = text(inside, "Code").unwrap_or_default();
    let message = text(inside, "Message").unwrap_or_default();
    (!code.is_empty() || !message.is_empty()).then_some((code, message))
}

/// The body of the end of an upload in parts : the number and the `ETag` of each part, in their order.
#[must_use]
pub fn complete_body(parts: &[(u32, String)]) -> String {
    let mut body = String::from("<CompleteMultipartUpload xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">");
    for (number, etag) in parts {
        body.push_str(&format!("<Part><PartNumber>{number}</PartNumber><ETag>{}</ETag></Part>", escape(etag)));
    }
    body.push_str("</CompleteMultipartUpload>");
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>backups</Name><Prefix>shop/</Prefix><KeyCount>2</KeyCount><MaxKeys>1000</MaxKeys><IsTruncated>true</IsTruncated><NextContinuationToken>1ueGcxLPRx1Tr/XYExHnhbYLgveDs2J/wm36Hy4vbOwM=</NextContinuationToken>
<Contents><Key>shop/a &amp; b.zip</Key><LastModified>2026-10-31T02:00:05.000Z</LastModified><ETag>&quot;9b2cf535f27731c974343645a3985328&quot;</ETag><Size>1024</Size><StorageClass>STANDARD</StorageClass></Contents>
<Contents><Key>shop/c.json</Key><LastModified>2026-10-31T02:00:06.000Z</LastModified><ETag>"x-2"</ETag><Size>12</Size><StorageClass>STANDARD_IA</StorageClass></Contents>
<CommonPrefixes><Prefix>shop/2026/</Prefix></CommonPrefixes></ListBucketResult>"#;

    #[test]
    fn a_list_of_objects_is_read_by_its_elements() {
        let contents = blocks(LISTING, "Contents");
        assert_eq!(contents.len(), 2);
        assert_eq!(text(contents[0], "Key").as_deref(), Some("shop/a & b.zip"));
        assert_eq!(text(contents[0], "ETag").as_deref(), Some("\"9b2cf535f27731c974343645a3985328\""));
        assert_eq!(text(contents[1], "Size").as_deref(), Some("12"));
        assert_eq!(text(LISTING, "IsTruncated").as_deref(), Some("true"));
        assert_eq!(text(LISTING, "KeyCount").as_deref(), Some("2"));
        // `<Prefix>` of the list and the ones of the folders, not `<Prefixes>`.
        assert_eq!(texts(LISTING, "Prefix"), ["shop/", "shop/2026/"]);
        assert_eq!(text("<a><Prefix/></a>", "Prefix").as_deref(), Some(""));
    }

    #[test]
    fn errors_and_entities_are_read_and_written() {
        let error = "<?xml version=\"1.0\"?><Error><Code>NoSuchBucket</Code><Message>The specified bucket does not exist</Message><BucketName>x</BucketName></Error>";
        assert_eq!(
            error_of(error),
            Some(("NoSuchBucket".to_owned(), "The specified bucket does not exist".to_owned()))
        );
        assert_eq!(error_of(LISTING), None);
        assert_eq!(decode("a&#38;b&#x3C;c&gt;&unknown;&"), "a&b<c>&unknown;&");
        assert_eq!(decode("<![CDATA[a<b]]>"), "a<b");
        assert_eq!(escape("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
        let body = complete_body(&[(1, "\"e1\"".to_owned()), (2, "\"e2\"".to_owned())]);
        assert!(body.contains("<Part><PartNumber>2</PartNumber><ETag>&quot;e2&quot;</ETag></Part>"), "{body}");
    }
}
