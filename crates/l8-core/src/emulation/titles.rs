//! Turns a game file name into a readable title.
//!
//! Dump names follow the No-Intro / Redump style: `Monster Hunter Freedom Unite (Europe) (En,Fr,De).iso`.
//! Regions, languages, revisions and dump tags sit in brackets, so they are dropped; a leading product code
//! (`ULES01213 - …`) is dropped too. The user can still rename the game on its page.

/// `None` when nothing readable is left (the caller then keeps the bare file name).
pub fn clean_title(stem: &str) -> Option<String> {
    let mut text = String::with_capacity(stem.len());
    let mut depth = 0usize;
    for c in stem.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let mut text = text.replace('_', " ");
    // Scene-style names (`Need.for.Speed.Carbon`) use dots as spaces.
    if !text.contains(' ') && text.matches('.').count() >= 2 {
        text = text.replace('.', " ");
    }
    let text = strip_product_code(&text);
    let words: Vec<&str> = text.split_whitespace().collect();
    let title = words.join(" ").trim_matches(|c: char| c == '-' || c == ',' || c.is_whitespace()).to_owned();
    (!title.is_empty()).then_some(title)
}

/// `ULUS10391 - Title`, `BLES-00123 Title`, `CUSA01234 Title` → `Title`.
fn strip_product_code(text: &str) -> &str {
    let trimmed = text.trim_start();
    let bytes = trimmed.as_bytes();
    let letters = bytes.iter().take_while(|byte| byte.is_ascii_uppercase()).count();
    if letters != 4 {
        return text;
    }
    let rest = &trimmed[4..];
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits != 5 {
        return text;
    }
    let after = rest[5..].trim_start();
    let after = after.strip_prefix('-').map_or(after, str::trim_start);
    if after.is_empty() { text } else { after }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_regions_tags_and_codes() {
        let cases = [
            ("Monster Hunter Freedom Unite (Europe) (En,Fr,De,Es,It)", "Monster Hunter Freedom Unite"),
            ("Need for Speed - Most Wanted 5-1-0 (USA)", "Need for Speed - Most Wanted 5-1-0"),
            ("Super Mario 64 (U) [!]", "Super Mario 64"),
            ("ULES01213 - Monster Hunter Freedom Unite", "Monster Hunter Freedom Unite"),
            ("BLES-00123 Demon's Souls", "Demon's Souls"),
            ("Final_Fantasy_VII_(Disc_1)", "Final Fantasy VII"),
            ("Need.for.Speed.Carbon.Own.the.City", "Need for Speed Carbon Own the City"),
            ("Pokemon - Version Emeraude (France)", "Pokemon - Version Emeraude"),
            ("ABCD", "ABCD"),
        ];
        for (stem, expected) in cases {
            assert_eq!(clean_title(stem).as_deref(), Some(expected), "{stem}");
        }
        assert_eq!(clean_title("(USA) [!]"), None);
    }
}
