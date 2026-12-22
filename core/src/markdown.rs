//! Small parser for the subset of Discord's markdown the chat view renders:
//! **bold**, *italic*, __underline__, ~~strike~~, `code`, ```code blocks```,
//! quotes, # headings, - lists, bare URLs and mentions/custom emoji.
//!
//! Pure logic (no UI types) so it is unit-testable on a normal host.

use crate::models::User;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
    pub spoiler: bool,
    /// Image URL when this span is a custom emoji (`text` is `:name:`).
    pub emoji_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Span>),
    Heading(u8, Vec<Span>),
    Quote(Vec<Span>),
    ListItem(Vec<Span>),
    CodeBlock(String),
}

pub fn parse(content: &str, mentions: &[User]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut code: Option<Vec<&str>> = None;
    for line in content.lines() {
        let trimmed = line.trim_start();
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            match code.take() {
                Some(lines) => blocks.push(Block::CodeBlock(lines.join("\n"))),
                None => {
                    code = Some(Vec::new());
                    // Text after the opening fence is the language tag; if the
                    // fence closes on the same line, keep that text as code.
                    if let Some(end) = fence_rest.find("```") {
                        blocks.push(Block::CodeBlock(fence_rest[..end].to_string()));
                        code = None;
                    }
                }
            }
            continue;
        }
        if let Some(lines) = code.as_mut() {
            lines.push(line);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("> ") {
            blocks.push(Block::Quote(inline(rest, mentions)));
        } else if let Some(h) = heading(line) {
            blocks.push(Block::Heading(h.0, inline(h.1, mentions)));
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            blocks.push(Block::ListItem(inline(rest, mentions)));
        } else {
            blocks.push(Block::Paragraph(inline(line, mentions)));
        }
    }
    if let Some(lines) = code {
        blocks.push(Block::CodeBlock(lines.join("\n")));
    }
    blocks
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if (1..=3).contains(&hashes) && line[hashes..].starts_with(' ') {
        Some((hashes as u8, line[hashes + 1..].trim()))
    } else {
        None
    }
}

#[derive(Clone, Copy, Default)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    spoiler: bool,
}

fn flush(spans: &mut Vec<Span>, cur: &mut String, st: Style) {
    if cur.is_empty() {
        return;
    }
    spans.push(Span {
        text: std::mem::take(cur),
        bold: st.bold,
        italic: st.italic,
        underline: st.underline,
        strike: st.strike,
        spoiler: st.spoiler,
        ..Span::default()
    });
}

fn starts(chars: &[char], i: usize, pat: &str) -> bool {
    pat.chars()
        .enumerate()
        .all(|(k, c)| chars.get(i + k) == Some(&c))
}

fn contains_from(chars: &[char], from: usize, pat: &str) -> bool {
    (from..chars.len()).any(|j| starts(chars, j, pat))
}

fn is_word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric())
}

pub fn inline(line: &str, mentions: &[User]) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut spans = Vec::new();
    let mut cur = String::new();
    let mut st = Style::default();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            cur.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '`' {
            if let Some(off) = chars[i + 1..].iter().position(|x| *x == '`') {
                flush(&mut spans, &mut cur, st);
                let text: String = chars[i + 1..i + 1 + off].iter().collect();
                spans.push(Span {
                    text,
                    code: true,
                    ..Span::default()
                });
                i += off + 2;
                continue;
            }
        }
        if (starts(&chars, i, "http://") || starts(&chars, i, "https://"))
            && !(i > 0 && is_word(chars.get(i - 1)))
        {
            let mut end = i;
            while end < chars.len() && !chars[end].is_whitespace() && !"<>".contains(chars[end]) {
                end += 1;
            }
            while end > i && ".,!?;:)".contains(chars[end - 1]) {
                end -= 1;
            }
            flush(&mut spans, &mut cur, st);
            let url: String = chars[i..end].iter().collect();
            spans.push(Span {
                text: url.clone(),
                link: Some(url),
                underline: true,
                ..Span::default()
            });
            i = end;
            continue;
        }
        if c == '<' {
            if let Some(off) = chars[i + 1..].iter().take(80).position(|x| *x == '>') {
                let inner: String = chars[i + 1..i + 1 + off].iter().collect();
                if let Some((name, url)) = custom_emoji(&inner) {
                    flush(&mut spans, &mut cur, st);
                    spans.push(Span {
                        text: format!(":{name}:"),
                        emoji_url: Some(url),
                        ..Span::default()
                    });
                    i += off + 2;
                    continue;
                }
                if let Some(text) = special(&inner, mentions) {
                    cur.push_str(&text);
                    i += off + 2;
                    continue;
                }
            }
        }
        let mut toggled = false;
        for d in ["||", "**", "__", "~~", "*", "_"] {
            if !starts(&chars, i, d) {
                continue;
            }
            let len = d.chars().count();
            let flag = match d {
                "||" => &mut st.spoiler,
                "**" => &mut st.bold,
                "__" => &mut st.underline,
                "~~" => &mut st.strike,
                _ => &mut st.italic,
            };
            let closing = *flag;
            let first = d.chars().next();
            let prev = i.checked_sub(1).and_then(|p| chars.get(p));
            let next = chars.get(i + len);
            let ok = if closing {
                !prev.is_some_and(|c| c.is_whitespace()) && (d != "_" || !is_word(next))
            } else {
                // An opener must hug the text that follows it, and a lone `*`
                // must not be the first half of `**`.
                !next.is_none_or(|c| c.is_whitespace() || Some(*c) == first)
                    && contains_from(&chars, i + len, d)
                    && (d != "_" || !is_word(prev))
            };
            if ok {
                let new = !closing;
                // flush with the old style, then flip
                let before = st;
                flush(&mut spans, &mut cur, before);
                match d {
                    "||" => st.spoiler = new,
                    "**" => st.bold = new,
                    "__" => st.underline = new,
                    "~~" => st.strike = new,
                    _ => st.italic = new,
                }
                i += len;
                toggled = true;
                break;
            }
        }
        if toggled {
            continue;
        }
        cur.push(c);
        i += 1;
    }
    flush(&mut spans, &mut cur, st);
    spans
}

/// `<:name:id>` / `<a:name:id>` -> (name, CDN image URL).
fn custom_emoji(inner: &str) -> Option<(String, String)> {
    let animated = inner.starts_with("a:");
    let rest = inner
        .strip_prefix("a:")
        .or_else(|| inner.strip_prefix(':'))?;
    let (name, id) = rest.split_once(':')?;
    if name.is_empty() || id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    // Animated emoji are shown as their first frame (PNG).
    let _ = animated;
    Some((
        name.to_string(),
        format!("https://cdn.discordapp.com/emojis/{id}.png?size=48"),
    ))
}

/// `<@id>`, `<@!id>`, `<@&id>`, `<#id>`, `<:name:id>`, `<a:name:id>`.
fn special(inner: &str, mentions: &[User]) -> Option<String> {
    if let Some(id) = inner.strip_prefix("@&") {
        id.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| "@rola".to_string())
    } else if let Some(id) = inner.strip_prefix("@!").or_else(|| inner.strip_prefix('@')) {
        if !id.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let name = mentions
            .iter()
            .find(|u| u.id == id)
            .map(|u| u.display_name().to_string())
            .unwrap_or_else(|| "użytkownik".to_string());
        Some(format!("@{name}"))
    } else if let Some(id) = inner.strip_prefix('#') {
        id.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| "#kanał".to_string())
    } else {
        let rest = inner
            .strip_prefix("a:")
            .or_else(|| inner.strip_prefix(':'))?;
        let (name, id) = rest.split_once(':')?;
        (!name.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then(|| format!(":{name}:"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(spans: &[Span]) -> Vec<(&str, bool, bool)> {
        spans
            .iter()
            .map(|s| (s.text.as_str(), s.bold, s.italic))
            .collect()
    }

    #[test]
    fn bold_and_italic() {
        let s = inline("a **b** *c* d", &[]);
        assert_eq!(
            texts(&s),
            vec![
                ("a ", false, false),
                ("b", true, false),
                (" ", false, false),
                ("c", false, true),
                (" d", false, false)
            ]
        );
    }

    #[test]
    fn unmatched_delimiters_stay_literal() {
        let s = inline("2 * 3 and **oops", &[]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].text, "2 * 3 and **oops");
    }

    #[test]
    fn snake_case_is_not_italic() {
        let s = inline("use snake_case_name here", &[]);
        assert_eq!(s.len(), 1);
        assert!(!s[0].italic);
    }

    #[test]
    fn inline_code_keeps_delimiters_literal() {
        let s = inline("run `a**b**c` now", &[]);
        assert_eq!(s[1].text, "a**b**c");
        assert!(s[1].code && !s[1].bold);
    }

    #[test]
    fn links_strip_trailing_punctuation() {
        let s = inline("see https://example.com/x?a=1, ok", &[]);
        assert_eq!(s[1].link.as_deref(), Some("https://example.com/x?a=1"));
        assert_eq!(s[2].text, ", ok");
    }

    #[test]
    fn mentions_and_emoji() {
        let user = User {
            id: "42".into(),
            username: "ktos".into(),
            discriminator: "0".into(),
            global_name: Some("Ktoś".into()),
            avatar: None,
        };
        let s = inline("hej <@42> <:kek:123> <a:wow:9> <#5>", &[user]);
        let all: String = s.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(all, "hej @Ktoś :kek: :wow: #kanał");
        let emoji: Vec<_> = s.iter().filter_map(|x| x.emoji_url.as_deref()).collect();
        assert_eq!(emoji.len(), 2);
        assert!(emoji[0].ends_with("/emojis/123.png?size=48"));
    }

    #[test]
    fn spoilers() {
        let s = inline("a ||sekret|| b", &[]);
        assert_eq!(s.len(), 3);
        assert!(!s[0].spoiler && s[1].spoiler && !s[2].spoiler);
        assert_eq!(s[1].text, "sekret");
        // unclosed stays literal
        let s = inline("a || b", &[]);
        assert!(s.iter().all(|x| !x.spoiler));
    }

    #[test]
    fn blocks() {
        let b = parse(
            "# Tytuł\n> cytat\n- punkt\n```rs\nlet x = 1;\n```\nzwykły",
            &[],
        );
        assert!(matches!(b[0], Block::Heading(1, _)));
        assert!(matches!(b[1], Block::Quote(_)));
        assert!(matches!(b[2], Block::ListItem(_)));
        assert_eq!(b[3], Block::CodeBlock("let x = 1;".into()));
        assert!(matches!(b[4], Block::Paragraph(_)));
    }

    #[test]
    fn unclosed_code_block_is_kept() {
        let b = parse("```\nabc", &[]);
        assert_eq!(b, vec![Block::CodeBlock("abc".into())]);
    }
}
