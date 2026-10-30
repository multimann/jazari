//! Names as Flash CC stores them.

use std::borrow::Cow;

/// A library or timeline name as the Flash IDE shows it, for display only.
///
/// Flash CC writes characters that file names cannot hold (`<` and `>` in a
/// real file) into symbol names, timeline names and library file names as
/// the literal text `&#060`: a three-digit decimal code without a
/// semicolon, which the XML then escapes again (`&amp;#060`). Items are
/// keyed and referenced by the stored name, so keep that for lookups; this
/// returns the name with such codes (printable ASCII only) decoded, and any
/// other text unchanged.
pub fn display_name(name: &str) -> Cow<'_, str> {
    if !name.contains("&#") {
        return Cow::Borrowed(name);
    }
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(i) = rest.find("&#") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let decoded = after
            .get(..3)
            .filter(|d| d.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|d| d.parse::<u8>().ok())
            .filter(|c| (32..=126).contains(c))
            .map(char::from);
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[3..];
                rest = rest.strip_prefix(';').unwrap_or(rest);
            }
            None => {
                out.push_str("&#");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_cc_codes_are_decoded_for_display() {
        assert_eq!(display_name("art/&#060Spoke&#062"), "art/<Spoke>");
        assert_eq!(display_name("&#060Wheel&#062_0"), "<Wheel>_0");
        assert_eq!(display_name("a&#060;b"), "a<b", "a semicolon is tolerated");
        assert!(matches!(display_name("plain/Name"), Cow::Borrowed(_)));
    }

    #[test]
    fn other_text_is_left_alone() {
        assert_eq!(display_name("R&#1"), "R&#1");
        assert_eq!(display_name("&#300 &#007 &#"), "&#300 &#007 &#");
        assert_eq!(display_name("&#06x"), "&#06x");
        assert_eq!(display_name("سهم &#060"), "سهم <");
    }
}
