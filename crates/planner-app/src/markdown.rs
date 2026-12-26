//! A tiny Markdown reader for note previews: headings, bullet lists, paragraphs, and inside a line
//! **bold**, *italic*, `code`, [text](https://link) and [[note or item title]]. Nothing is fetched or run.

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Inline>),
    /// A bullet; the first number is how deep it is nested (0, 1, 2).
    Bullet(u8, Vec<Inline>),
    /// `1. text`: the number as typed.
    Numbered(u32, Vec<Inline>),
    Quote(Vec<Inline>),
    /// A fenced code block, lines kept as typed.
    Code(Vec<String>),
    Rule,
    Table(Table),
    Paragraph(Vec<Inline>),
    Blank,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub header: Vec<Vec<Inline>>,
    pub align: Vec<Align>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        code: bool,
    },
    /// `[text](url)`: only web addresses are made clickable.
    Link { text: String, url: String },
    /// `[[title]]`
    Wiki(String),
}

pub fn parse(source: &str) -> Vec<Block> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            out.push(Block::Blank);
            i += 1;
            continue;
        }
        if trimmed.starts_with("```") {
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i].to_string());
                i += 1;
            }
            i += 1; // the closing fence (or the end of the text)
            out.push(Block::Code(code));
            continue;
        }
        if let Some((table, used)) = table_at(&lines[i..]) {
            out.push(Block::Table(table));
            i += used;
            continue;
        }
        i += 1;
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=3).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            out.push(Block::Heading(hashes as u8, inline(trimmed[hashes..].trim())));
            continue;
        }
        let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.len() >= 3
            && ["-", "*", "_"]
                .iter()
                .any(|m| compact.chars().all(|c| m.starts_with(c)))
        {
            out.push(Block::Rule);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ").or_else(|| trimmed.strip_prefix('>')) {
            out.push(Block::Quote(inline(rest.trim_start())));
            continue;
        }
        let indent = (line.len() - trimmed.len()) / 2;
        let mut matched = false;
        for marker in ["- ", "* ", "• "] {
            if let Some(rest) = trimmed.strip_prefix(marker) {
                out.push(Block::Bullet(indent.min(2) as u8, inline(rest)));
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }
        let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
        if (1..=6).contains(&digits) && trimmed[digits..].starts_with(". ") {
            let n = trimmed[..digits].parse().unwrap_or(1);
            out.push(Block::Numbered(n, inline(trimmed[digits + 2..].trim())));
            continue;
        }
        out.push(Block::Paragraph(inline(trimmed)));
    }
    out
}

/// A table starts with a header line and a `|---|---|` line; the rows run until a line without a pipe.
fn table_at(lines: &[&str]) -> Option<(Table, usize)> {
    let head = lines.first()?.trim();
    let rule = lines.get(1)?.trim();
    if !head.contains('|') || !rule.contains('-') {
        return None;
    }
    let rule_cells = split_row(rule);
    let aligns: Option<Vec<Align>> = rule_cells
        .iter()
        .map(|c| {
            let c = c.trim();
            let core = c.trim_matches(':');
            if core.is_empty() || !core.chars().all(|ch| ch == '-') {
                return None;
            }
            Some(match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                _ => Align::Left,
            })
        })
        .collect();
    let align = aligns?;
    let header: Vec<Vec<Inline>> = split_row(head).iter().map(|c| inline(c.trim())).collect();
    if header.len() != align.len() {
        return None;
    }
    let mut rows = Vec::new();
    let mut used = 2;
    for line in &lines[2..] {
        let t = line.trim();
        if t.is_empty() || !t.contains('|') {
            break;
        }
        let mut cells: Vec<Vec<Inline>> = split_row(t).iter().map(|c| inline(c.trim())).collect();
        cells.resize(header.len(), Vec::new());
        rows.push(cells);
        used += 1;
    }
    Some((Table { header, align, rows }, used))
}

/// Splits `| a | b |` into its cells; a `\|` stays inside a cell.
fn split_row(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cells.last_mut().unwrap().push('|');
        } else if c == '|' {
            cells.push(String::new());
        } else {
            cells.last_mut().unwrap().push(c);
        }
    }
    cells
}

fn plain(text: &str, bold: bool, italic: bool) -> Inline {
    Inline::Text {
        text: text.to_string(),
        bold,
        italic,
        code: false,
    }
}

/// Reads one line. Unclosed markers stay as literal text.
pub fn inline(line: &str) -> Vec<Inline> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<Inline> = Vec::new();
    let mut buf = String::new();
    let (mut bold, mut italic) = (false, false);
    let mut i = 0;

    let flush = |buf: &mut String, out: &mut Vec<Inline>, bold: bool, italic: bool| {
        if !buf.is_empty() {
            out.push(plain(buf, bold, italic));
            buf.clear();
        }
    };
    let find = |from: usize, pat: &[char]| -> Option<usize> {
        (from..chars.len().saturating_sub(pat.len() - 1)).find(|&k| chars[k..k + pat.len()] == *pat)
    };

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '[' && next == Some('[') {
            if let Some(end) = find(i + 2, &[']', ']']) {
                let title: String = chars[i + 2..end].iter().collect();
                if !title.trim().is_empty() {
                    flush(&mut buf, &mut out, bold, italic);
                    out.push(Inline::Wiki(title.trim().to_string()));
                    i = end + 2;
                    continue;
                }
            }
        }
        if c == '[' {
            if let Some(close) = find(i + 1, &[']', '(']) {
                if let Some(end) = find(close + 2, &[')']) {
                    let text: String = chars[i + 1..close].iter().collect();
                    let url: String = chars[close + 2..end].iter().collect();
                    flush(&mut buf, &mut out, bold, italic);
                    out.push(Inline::Link { text, url });
                    i = end + 1;
                    continue;
                }
            }
        }
        if c == '`' {
            if let Some(end) = find(i + 1, &['`']) {
                flush(&mut buf, &mut out, bold, italic);
                out.push(Inline::Text {
                    text: chars[i + 1..end].iter().collect(),
                    bold,
                    italic,
                    code: true,
                });
                i = end + 1;
                continue;
            }
        }
        if c == '*' && next == Some('*') && (bold || find(i + 2, &['*', '*']).is_some()) {
            flush(&mut buf, &mut out, bold, italic);
            bold = !bold;
            i += 2;
            continue;
        }
        if c == '*' && next == Some('*') {
            // An unclosed "**" stays as it was typed.
            buf.push_str("**");
            i += 2;
            continue;
        }
        if c == '*' && (italic || find(i + 1, &['*']).is_some()) {
            flush(&mut buf, &mut out, bold, italic);
            italic = !italic;
            i += 1;
            continue;
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut buf, &mut out, bold, italic);
    out
}

/// True for addresses that may be handed to the system browser.
pub fn is_web_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("https://") || u.starts_with("http://")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Inline {
        plain(t, false, false)
    }

    #[test]
    fn blocks() {
        let b = parse("# Titlu\n\n- unu\n* doi\nText simplu");
        assert!(matches!(b[0], Block::Heading(1, _)));
        assert_eq!(b[1], Block::Blank);
        assert!(matches!(b[2], Block::Bullet(0, _)));
        assert!(matches!(b[3], Block::Bullet(0, _)));
        assert!(matches!(b[4], Block::Paragraph(_)));
        assert!(matches!(parse("#fără spațiu")[0], Block::Paragraph(_)));
        assert!(matches!(parse("### trei")[0], Block::Heading(3, _)));
    }

    #[test]
    fn emphasis_links_and_wiki_links() {
        assert_eq!(
            inline("a **b** *c*"),
            vec![text("a "), plain("b", true, false), text(" "), plain("c", false, true)]
        );
        assert_eq!(
            inline("vezi [[Grădina de pe balcon]] și [DOI](https://doi.org/x)"),
            vec![
                text("vezi "),
                Inline::Wiki("Grădina de pe balcon".into()),
                text(" și "),
                Inline::Link {
                    text: "DOI".into(),
                    url: "https://doi.org/x".into()
                }
            ]
        );
    }

    #[test]
    fn unclosed_markers_stay_literal() {
        assert_eq!(inline("2 * 3 = 6"), vec![text("2 * 3 = 6")]);
        assert_eq!(inline("[[deschis"), vec![text("[[deschis")]);
        assert_eq!(inline("[a](b"), vec![text("[a](b")]);
        assert_eq!(inline("**fără sfârșit"), vec![text("**fără sfârșit")]);
    }

    #[test]
    fn only_web_addresses_are_links() {
        assert!(is_web_url("https://a.b"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url("file:///etc/passwd"));
    }

    #[test]
    fn tables_lists_quotes_code_and_rules() {
        let t = parse("| Metodă | AUC |\n|:--|--:|\n| A | 0,81 |\n| B | 0,77 |\nafară");
        let Block::Table(table) = &t[0] else { panic!("{t:?}") };
        assert_eq!(table.header.len(), 2);
        assert_eq!(table.align, vec![Align::Left, Align::Right]);
        assert_eq!(table.rows.len(), 2);
        assert!(matches!(t[1], Block::Paragraph(_)));
        // A single line with a pipe is only text.
        assert!(matches!(parse("a | b")[0], Block::Paragraph(_)));
        let b = parse("1. unu\n2. doi\n  - sub\n> citat\n---\n```\nlet x = 1;\n```");
        assert!(matches!(b[0], Block::Numbered(1, _)));
        assert!(matches!(b[1], Block::Numbered(2, _)));
        assert!(matches!(b[2], Block::Bullet(1, _)));
        assert!(matches!(b[3], Block::Quote(_)));
        assert_eq!(b[4], Block::Rule);
        assert_eq!(b[5], Block::Code(vec!["let x = 1;".to_string()]));
        // An unclosed fence runs to the end; an escaped pipe stays in its cell.
        assert_eq!(parse("```\nx"), vec![Block::Code(vec!["x".to_string()])]);
        let Block::Table(t) = &parse("| a |\n|---|\n| x \\| y |")[0] else {
            panic!()
        };
        assert_eq!(t.rows[0][0], vec![text("x | y")]);
    }
}
