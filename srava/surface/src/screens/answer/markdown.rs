//! An agent's reply, as the small set of shapes the design draws.
//!
//! The answer card renders these by building elements and setting
//! `textContent`. That is why this is a closed enum of plain strings and not an
//! HTML fragment: a `Block` cannot express markup, so no reply can smuggle any
//! through. The grammar is deliberately small — every shape it cannot express
//! is a shape that cannot carry a surprise.

/// One piece of a reply.
///
/// `Debug` names the shape and its size, never the agent's text.
#[derive(Clone, PartialEq, Eq)]
pub enum Block {
    /// Anything the grammar did not recognise. Shown plainly, never
    /// dropped and never guessed at.
    Para(String),
    Heading(String),
    List {
        ordered: bool,
        items: Vec<String>,
    },
    Code(String),
    Note(String),
    /// A pipe table: its header cells, then each row's cells as written. A
    /// row is not cut or padded to the header's width — a cell the agent sent
    /// is a cell shown, and a short row is drawn short.
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let chars = |text: &str| text.chars().count();
        match self {
            Self::Para(text) => write!(f, "Para({} chars)", chars(text)),
            Self::Heading(text) => write!(f, "Heading({} chars)", chars(text)),
            Self::List { ordered, items } => {
                write!(f, "List(ordered: {ordered}, {} items)", items.len())
            }
            Self::Code(text) => write!(f, "Code({} chars)", chars(text)),
            Self::Note(text) => write!(f, "Note({} chars)", chars(text)),
            Self::Table { header, rows } => {
                write!(f, "Table({} columns, {} rows)", header.len(), rows.len())
            }
        }
    }
}

/// A run of a block's text, and how it is set.
///
/// Derived from a block's plain string by `spans`, at the edge that draws
/// it: the grammar's blocks stay plain strings, and emphasis is a way of
/// reading one rather than a second shape to keep in step. Still no slot
/// for markup — every variant is text, and a link's URL is text shown
/// beside its words, never a target.
#[derive(Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    /// `**strong**`
    Strong(String),
    /// `*emphasis*`
    Emph(String),
    /// `` `code` ``
    Code(String),
    /// `[text](url)`: both halves kept, neither followable.
    Link {
        text: String,
        url: String,
    },
}

impl std::fmt::Debug for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let chars = |text: &str| text.chars().count();
        match self {
            Self::Text(text) => write!(f, "Text({} chars)", chars(text)),
            Self::Strong(text) => write!(f, "Strong({} chars)", chars(text)),
            Self::Emph(text) => write!(f, "Emph({} chars)", chars(text)),
            Self::Code(text) => write!(f, "Code({} chars)", chars(text)),
            Self::Link { text, url } => {
                write!(f, "Link({} chars, {} chars)", chars(text), chars(url))
            }
        }
    }
}

/// A block's text, as spans.
///
/// A marker that does not close — a lone `*`, an unmatched backtick, a
/// bracket with no `(url)` after it — is text, kept as sent. Only a
/// marker that pairs is consumed, and what it held is kept whole.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;

    while let Some(ch) = rest.chars().next() {
        let before = plain.chars().next_back().or_else(|| last_char(&out));
        let found = match ch {
            '`' => code(rest),
            '*' if rest.starts_with("**") => strong(rest),
            '*' => emph(rest, before),
            '[' => link(rest),
            _ => None,
        };
        if let Some((span, used)) = found {
            if !plain.is_empty() {
                out.push(Span::Text(std::mem::take(&mut plain)));
            }
            out.push(span);
            rest = &rest[used..];
        } else {
            // `**` that does not pair is two characters of text, not a
            // `*` to retry as emphasis on the next pass.
            let step = if rest.starts_with("**") {
                2
            } else {
                ch.len_utf8()
            };
            plain.push_str(&rest[..step]);
            rest = &rest[step..];
        }
    }
    if !plain.is_empty() {
        out.push(Span::Text(plain));
    }
    out
}

/// The last character a span ends with, so emphasis can see what precedes it.
fn last_char(out: &[Span]) -> Option<char> {
    out.last().and_then(|span| match span {
        Span::Text(t) | Span::Strong(t) | Span::Emph(t) | Span::Code(t) => t.chars().next_back(),
        Span::Link { .. } => Some(')'),
    })
}

/// `` `code` ``, when a second backtick closes it around something.
fn code(rest: &str) -> Option<(Span, usize)> {
    let inner = &rest[1..];
    let end = inner.find('`')?;
    if end == 0 {
        return None;
    }
    Some((Span::Code(inner[..end].to_owned()), end + 2))
}

/// `**strong**`, when the pair hugs its words: `** a **` is two markers
/// and some spaces, not a claim of weight.
fn strong(rest: &str) -> Option<(Span, usize)> {
    let inner = &rest[2..];
    let end = inner.find("**")?;
    let body = &inner[..end];
    if body.is_empty()
        || body.starts_with(char::is_whitespace)
        || body.ends_with(char::is_whitespace)
    {
        return None;
    }
    Some((Span::Strong(body.to_owned()), end + 4))
}

/// `*emphasis*`, held to word edges on both sides, so `2*3*4` and
/// `a * b * c` stay arithmetic.
fn emph(rest: &str, before: Option<char>) -> Option<(Span, usize)> {
    if before.is_some_and(char::is_alphanumeric) {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find('*')?;
    let body = &inner[..end];
    if body.is_empty()
        || body.starts_with(char::is_whitespace)
        || body.ends_with(char::is_whitespace)
    {
        return None;
    }
    let after = inner[end + 1..].chars().next();
    if after.is_some_and(|c| c.is_alphanumeric() || c == '*') {
        return None;
    }
    Some((Span::Emph(body.to_owned()), end + 2))
}

/// `[text](url)`, when both halves are there and the URL is one word.
fn link(rest: &str) -> Option<(Span, usize)> {
    let close = rest.find("](")?;
    let text = &rest[1..close];
    if text.is_empty() || text.contains(['[', ']']) {
        return None;
    }
    let after = &rest[close + 2..];
    let end = after.find(')')?;
    let url = &after[..end];
    if url.is_empty() || url.contains(char::is_whitespace) {
        return None;
    }
    Some((
        Span::Link {
            text: text.to_owned(),
            url: url.to_owned(),
        },
        close + 2 + end + 1,
    ))
}

/// A reply still being written, as the blocks it is becoming.
///
/// The card draws a streaming reply in the shapes it will finish in, so
/// nothing jumps from raw marks to a table at the end. What arrives
/// last is often half a mark, and read literally it would flash as `**`, a
/// row of pipes, or a lone `#` before the rest lands. So the tail is read
/// ahead: a mark still open is closed where the text stops, and a mark with
/// nothing after it yet is held back until it has some. Nothing is lost —
/// every character is shown again, as sent, the moment the turn finishes and
/// `parse` reads the whole reply.
pub fn parse_partial(text: &str) -> Vec<Block> {
    parse(&settled(text))
}

/// The reply so far, with its unfinished tail made readable.
fn settled(text: &str) -> String {
    // Inside an unclosed fence everything is code, drawn as sent.
    let fences = text
        .lines()
        .filter(|l| l.trim_start().starts_with("```"))
        .count();
    if fences % 2 == 1 {
        return text.to_owned();
    }
    let (head, last) = match text.rfind('\n') {
        Some(at) => (&text[..=at], &text[at + 1..]),
        None => ("", text),
    };
    let lines: Vec<&str> = head.lines().collect();
    let tail = last.trim();

    // A table is held until its rule is whole: a header on its own, or with
    // half a rule under it, reads as a line of pipes.
    let prev = lines.last().map(|l| l.trim());
    let before = lines.len().checked_sub(2).and_then(|i| lines.get(i));
    let header_waiting = prev.is_some_and(|p| {
        p.starts_with('|')
            && !before.is_some_and(|b| b.trim().starts_with('|'))
            && !opens_table(p, Some(tail))
            && (tail.is_empty() || tail.starts_with('|'))
    });
    if header_waiting {
        return lines[..lines.len() - 1].join("\n");
    }
    // A header still being typed, with no row above it to belong to.
    if tail.starts_with('|') && !prev.is_some_and(|p| p.starts_with('|')) {
        return head.to_owned();
    }
    // A marker with nothing after it yet: `##`, a bare `-`, a lone `>`.
    if tail.chars().all(|c| c == '#') || matches!(tail, "-" | "*" | "+" | ">") {
        return head.to_owned();
    }
    head.to_owned() + &closed(last)
}

/// The last line, its open marks closed where it stops: `**bold wor` reads
/// as bold already, and a marker with nothing after it waits.
fn closed(line: &str) -> String {
    let mut line = line.to_owned();
    // A link whose URL is still arriving shows its words; one whose words
    // are still arriving waits from its bracket.
    if let Some(open) = line.rfind('[')
        && !line[open..].contains(')')
    {
        let words = line[open + 1..]
            .find("](")
            .map(|mid| line[open + 1..open + 1 + mid].to_owned());
        line.truncate(open);
        if let Some(words) = words {
            line.push_str(&words);
        }
    }
    if line.matches('`').count() % 2 == 1 {
        close(&mut line, "`");
    }
    if line.matches("**").count() % 2 == 1 {
        close(&mut line, "**");
    }
    // A lone trailing `*` may be the first half of `**`.
    if line.ends_with('*') && !line.ends_with("**") {
        line.pop();
    }
    line
}

/// Closes the last `marker` in `line`, or drops it if nothing follows it.
fn close(line: &mut String, marker: &str) {
    let Some(at) = line.rfind(marker) else { return };
    let after = &line[at + marker.len()..];
    if after.trim().is_empty() || after.starts_with(char::is_whitespace) {
        line.truncate(at);
    } else {
        // `**2 ` closes as `**2**`: a mark must hug its words, and the space
        // is the next word's, which the next redraw brings back.
        line.truncate(line.trim_end().len());
        line.push_str(marker);
    }
}

/// An agent's reply, as blocks.
///
/// Line-oriented and single-pass. Unrecognised input becomes `Para`, which
/// is "nothing is dropped" applied to a grammar: no line is dropped and none is guessed at.
pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut lines = text.lines().peekable();

    while let Some(line) = lines.next() {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        // A fence runs to the closing fence, or to the end of the reply if
        // the agent never wrote one. Its lines are kept exactly as sent.
        //
        // Both fence lines can carry text of their own: an info string on
        // the opening one (```rust), and — because a fence only has to
        // start the line — an entire sentence that merely happens to begin
        // with backticks. "Nothing is dropped" admits no exception for either, so whatever
        // rides along becomes a `Para` of its own rather than vanishing
        // with the fence. Two words in particular must not be guessed at:
        // text after the opening fence is not known to be a language, and
        // text after the closing one is prose the fence never covered.
        if let Some(info) = trimmed.strip_prefix("```") {
            let info = info.trim();
            if !info.is_empty() {
                blocks.push(Block::Para(info.to_owned()));
            }
            let mut body = Vec::new();
            let mut trailing = None;
            for line in lines.by_ref() {
                if let Some(after) = line.trim().strip_prefix("```") {
                    let after = after.trim();
                    if !after.is_empty() {
                        trailing = Some(after.to_owned());
                    }
                    break;
                }
                body.push(line);
            }
            blocks.push(Block::Code(body.join("\n")));
            if let Some(after) = trailing {
                blocks.push(Block::Para(after));
            }
            continue;
        }

        // A marker with nothing after it (`#`, `> NOTE:`, `-`) still carries
        // the marker itself: the agent sent that line, so it is kept as a
        // `Para` of the line rather than a heading, note or list item whose
        // text reads as nothing.
        if let Some(rest) = heading(trimmed) {
            if rest.is_empty() {
                blocks.push(Block::Para(trimmed.to_owned()));
            } else {
                blocks.push(Block::Heading(rest.to_owned()));
            }
            continue;
        }

        if let Some(rest) = note(trimmed) {
            if rest.is_empty() {
                blocks.push(Block::Para(trimmed.to_owned()));
            } else {
                blocks.push(Block::Note(rest.to_owned()));
            }
            continue;
        }

        // A table is a pipe row with a rule under it. The rule is what
        // makes it one: a line that merely starts with `|` is prose, and
        // falls through to `Para` like any other line the grammar does not
        // claim. Rows run until a line that is not a pipe row.
        if opens_table(trimmed, lines.peek().copied()) {
            lines.next();
            let header = cells(trimmed);
            let mut rows = Vec::new();
            while let Some(next) = lines.peek() {
                let next = next.trim();
                if !next.starts_with('|') {
                    break;
                }
                rows.push(cells(next));
                lines.next();
            }
            blocks.push(Block::Table { header, rows });
            continue;
        }

        if let Some((ordered, first)) = item(trimmed) {
            if first.is_empty() {
                blocks.push(Block::Para(trimmed.to_owned()));
                continue;
            }
            let mut items = vec![first.to_owned()];
            // Consecutive items of the same kind are one list. An item whose
            // own text is blank does not join the list (it would read
            // as nothing); it is left for the next iteration to fall
            // through to `Para`, same as a lone blank marker would.
            while let Some(next) = lines.peek() {
                match item(next.trim()) {
                    Some((same, rest)) if same == ordered && !rest.is_empty() => {
                        items.push(rest.to_owned());
                        lines.next();
                    }
                    _ => break,
                }
            }
            blocks.push(Block::List { ordered, items });
            continue;
        }

        // A paragraph runs until a blank line or the start of another
        // block, and its lines join as one: an agent wraps a long sentence
        // across lines, and each line drawn as a paragraph of its own would
        // break it in pieces. Joined with a space, so nothing is dropped.
        let mut para = trimmed.to_owned();
        while let Some(next) = lines.peek() {
            let next = next.trim();
            let after = lines.clone().nth(1);
            if next.is_empty() || starts_block(next) || opens_table(next, after) {
                break;
            }
            para.push(' ');
            para.push_str(next);
            lines.next();
        }
        blocks.push(Block::Para(para));
    }

    blocks
}

/// Whether a line opens a block of its own, and so ends a paragraph.
fn starts_block(line: &str) -> bool {
    line.starts_with("```")
        || heading(line).is_some()
        || note(line).is_some()
        || item(line).is_some()
}

/// Whether `line` is a table's header: a pipe row with a rule under it.
fn opens_table(line: &str, next: Option<&str>) -> bool {
    line.starts_with('|') && next.is_some_and(|next| rule(next.trim()))
}

/// A table's rule: `|---|:--:|`, cells of dashes with an optional colon at
/// either end, and at least one dash in each.
fn rule(line: &str) -> bool {
    line.starts_with('|')
        && cells(line).iter().all(|cell| {
            let dashes = cell.trim_start_matches(':').trim_end_matches(':');
            !dashes.is_empty() && dashes.chars().all(|c| c == '-')
        })
}

/// A pipe row's cells, trimmed. The outer pipes are the row's edges, not
/// cells; `\|` is a pipe inside a cell rather than between two.
fn cells(line: &str) -> Vec<String> {
    let inner = line.strip_prefix('|').unwrap_or(line);
    let inner = inner
        .strip_suffix('|')
        .filter(|stripped| !stripped.ends_with('\\'))
        .unwrap_or(inner);
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => out.push(std::mem::take(&mut cell).trim().to_owned()),
            _ => cell.push(c),
        }
    }
    out.push(cell.trim().to_owned());
    out
}

/// `#`, `##` or `###`, then a space or the end of the line, and the text
/// after it. `#hashtag` is a word, not a heading.
fn heading(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('#')?;
    let rest = rest.strip_prefix('#').unwrap_or(rest);
    let rest = rest.strip_prefix('#').unwrap_or(rest);
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(rest.trim())
}

/// A callout: `> NOTE:` and what it says.
fn note(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('>')?.trim_start();
    let rest = rest.strip_prefix("NOTE:")?;
    Some(rest.trim())
}

/// One list item: whether it is numbered, and its text.
///
/// `-`, `*` and `+` open an unordered item, and `1.` or `1)` a numbered one —
/// the markers `CommonMark` names, since an agent writes whichever it writes.
fn item(line: &str) -> Option<(bool, &str)> {
    for bullet in ["-", "*", "+"] {
        if let Some(rest) = line.strip_prefix(bullet)
            && (rest.is_empty() || rest.starts_with(' '))
        {
            return Some((false, rest.trim()));
        }
    }
    // `12. ` as readily as `1. ` — the number itself is not kept, because
    // the answer card renders an ordered list and the browser numbers it.
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    let (number, rest) = line.split_at(digits);
    if number.is_empty() {
        return None;
    }
    let rest = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((true, rest.trim()))
}

/// What a person takes away from a block they copy, or `None` for a block
/// that is only read.
///
/// A fence is copied exactly as sent: code is what a person pastes most. A
/// table with at least two rows is copied as tab-separated text, the one
/// shape that pastes into a spreadsheet as cells and still reads as columns
/// in a note; a table of one row is a sentence set as a table. A cell is
/// copied as it is drawn — marks read, a link's words then its URL — and a
/// tab or line break inside one becomes a space, so a cell stays a cell. A
/// short row stays short. Everything else is prose, already selectable.
pub fn copy(block: &Block) -> Option<String> {
    match block {
        Block::Code(text) if !text.is_empty() => Some(text.clone()),
        Block::Table { header, rows } if rows.len() >= 2 => Some(
            std::iter::once(header)
                .chain(rows)
                .map(|row| {
                    row.iter()
                        .map(|cell| cell_text(cell))
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => None,
    }
}

/// One cell, as the text it is drawn as.
fn cell_text(cell: &str) -> String {
    spans(cell)
        .into_iter()
        .map(|span| match span {
            Span::Text(t) | Span::Strong(t) | Span::Emph(t) | Span::Code(t) => t,
            Span::Link { text, url } => format!("{text} ({url})"),
        })
        .collect::<String>()
        .replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_line_is_a_paragraph() {
        assert_eq!(
            parse("Hello there."),
            vec![Block::Para("Hello there.".to_owned())]
        );
    }

    #[test]
    fn hashes_open_a_heading() {
        assert_eq!(
            parse("## Findings"),
            vec![Block::Heading("Findings".to_owned())]
        );
    }

    #[test]
    fn dashes_gather_into_one_unordered_list() {
        assert_eq!(
            parse("- one\n- two"),
            vec![Block::List {
                ordered: false,
                items: vec!["one".to_owned(), "two".to_owned()],
            }]
        );
    }

    #[test]
    fn numbers_gather_into_one_ordered_list() {
        assert_eq!(
            parse("1. first\n2. second"),
            vec![Block::List {
                ordered: true,
                items: vec!["first".to_owned(), "second".to_owned()],
            }]
        );
    }

    #[test]
    fn a_fence_holds_its_lines_verbatim() {
        assert_eq!(
            parse("```\nlet x = 1;\n```"),
            vec![Block::Code("let x = 1;".to_owned())]
        );
    }

    #[test]
    fn a_note_is_its_own_block() {
        assert_eq!(
            parse("> NOTE: check the grant."),
            vec![Block::Note("check the grant.".to_owned())]
        );
    }

    /// Blank lines separate blocks and are not themselves blocks.
    #[test]
    fn blank_lines_do_not_become_paragraphs() {
        assert_eq!(
            parse("one\n\ntwo"),
            vec![Block::Para("one".to_owned()), Block::Para("two".to_owned()),]
        );
    }

    /// An unterminated fence still yields its content rather than swallowing
    /// the rest of the reply. Nothing is dropped.
    #[test]
    fn an_unclosed_fence_still_yields_its_lines() {
        assert_eq!(
            parse("```\nstranded"),
            vec![Block::Code("stranded".to_owned())]
        );
    }

    /// The safety argument, made executable. Markup in a reply is text in a
    /// paragraph — the grammar has no shape that could carry it as markup,
    /// and the answer card sets every one of these through `textContent`.
    #[test]
    fn inert_markup_in_a_reply_is_text_and_nothing_else() {
        let hostile = "<script>alert(1)</script>";
        assert_eq!(parse(hostile), vec![Block::Para(hostile.to_owned())]);

        let img = r#"<img src=x onerror="alert(1)">"#;
        assert_eq!(parse(img), vec![Block::Para(img.to_owned())]);
    }

    /// Markup inside a recognised shape is still only text.
    #[test]
    fn markup_inside_a_heading_is_still_text() {
        assert_eq!(
            parse("# <b>bold</b>"),
            vec![Block::Heading("<b>bold</b>".to_owned())]
        );
    }

    /// Every input produces something. The parser has no path that discards.
    /// A bare marker (`#`, `-`, `1.`, `>`) has no text of its own to strip,
    /// so it survives as a `Para` of the whole line rather than an empty
    /// heading, item or note. A bare fence is the one exception: its
    /// marker opens a code block rather than becoming its content, the same
    /// as a fence with a body, so an empty body is the correct result.
    #[test]
    fn nothing_is_ever_dropped() {
        // Adversarial as well as bare: a reply that merely begins with
        // backticks, an info string, prose after a closing fence, and the
        // markers that carry their own text. Each of these is a way a
        // fence-first grammar drops characters.
        let inputs = [
            "",
            "   ",
            "#",
            "-",
            "1.",
            ">",
            "```",
            "```rust\nlet x = 1;\n```",
            "```diff is the format I used.\nThe change is safe.\nDone.",
            "```\nfn a(){}\n``` and that concludes the patch.",
            "2. . hidden",
            "> NOTE:",
            "café 日本語 — em-dash",
            "| a | b |\n|---|---|\n| 1 | 2 | 3 |\n| short |",
            "| not a table |\nbecause no rule follows",
            "Scores:\n| x \\| y | z |\n|:--|--:|\n| q | r |",
        ];
        for input in inputs {
            let blocks = parse(input);
            let rejoined: String = blocks
                .iter()
                .map(|b| match b {
                    Block::Para(t) | Block::Heading(t) | Block::Code(t) | Block::Note(t) => {
                        t.clone()
                    }
                    Block::List { items, .. } => items.join(""),
                    Block::Table { header, rows } => {
                        header.join("") + &rows.iter().map(|r| r.join("")).collect::<String>()
                    }
                })
                .collect();
            // Every non-marker, non-space character the agent sent must
            // still be somewhere in the output. Comparing whole strings
            // would be comparing against a re-implementation of the
            // grammar; comparing the characters is comparing against "nothing
            // is dropped" itself, which is the rule this test exists for. Only the
            // structural markers the grammar consumes are exempt.
            let survives: String = rejoined.chars().filter(|c| !c.is_whitespace()).collect();
            for ch in input.chars().filter(|c| !c.is_whitespace()) {
                if "`#->|:\\".contains(ch) || ch.is_ascii_digit() || ch == '.' {
                    continue;
                }
                assert!(
                    survives.contains(ch),
                    "input {input:?} lost {ch:?} — got {blocks:?}"
                );
            }
        }
    }

    /// A hash that does not stand apart is part of a word.
    #[test]
    fn a_hashtag_is_a_word_not_a_heading() {
        assert_eq!(
            parse("#srava ships today"),
            vec![Block::Para("#srava ships today".to_owned())]
        );
    }

    /// An agent wraps a long sentence; it is still one paragraph.
    #[test]
    fn wrapped_lines_are_one_paragraph() {
        assert_eq!(
            parse("The capture is\nwhat you saw.\n\nNext."),
            vec![
                Block::Para("The capture is what you saw.".to_owned()),
                Block::Para("Next.".to_owned()),
            ]
        );
    }

    /// A paragraph ends where another block begins, blank line or not.
    #[test]
    fn a_paragraph_ends_where_a_list_begins() {
        assert_eq!(
            parse("Two things:\n- one\n- two"),
            vec![
                Block::Para("Two things:".to_owned()),
                Block::List {
                    ordered: false,
                    items: vec!["one".to_owned(), "two".to_owned()],
                },
            ]
        );
    }

    /// Every marker `CommonMark` names opens an item.
    #[test]
    fn stars_pluses_and_parenthesised_numbers_are_items() {
        assert_eq!(
            parse("* one\n* two"),
            vec![Block::List {
                ordered: false,
                items: vec!["one".to_owned(), "two".to_owned()],
            }]
        );
        assert_eq!(
            parse("+ one"),
            vec![Block::List {
                ordered: false,
                items: vec!["one".to_owned()],
            }]
        );
        assert_eq!(
            parse("1) first\n2) second"),
            vec![Block::List {
                ordered: true,
                items: vec!["first".to_owned(), "second".to_owned()],
            }]
        );
    }

    /// An item whose own text begins with a marker keeps it. The marker
    /// that opened the list is consumed once, not everywhere it recurs.
    #[test]
    fn a_list_item_keeps_a_marker_that_is_its_own_text() {
        assert_eq!(
            parse("2. . hidden"),
            vec![Block::List {
                ordered: true,
                items: vec![". hidden".to_owned()],
            }]
        );
    }

    fn owned(cells: &[&str]) -> Vec<String> {
        cells.iter().map(|c| (*c).to_owned()).collect()
    }

    /// The shape that arrived as one line of pipes: a header, a rule, rows.
    #[test]
    fn a_pipe_row_with_a_rule_under_it_is_a_table() {
        assert_eq!(
            parse(
                "Final:\n| | Score |\n|---|---|\n| India | 32/4 |\n| Japan | 30/3 |\n\nIndia won."
            ),
            vec![
                Block::Para("Final:".to_owned()),
                Block::Table {
                    header: owned(&["", "Score"]),
                    rows: vec![owned(&["India", "32/4"]), owned(&["Japan", "30/3"])],
                },
                Block::Para("India won.".to_owned()),
            ]
        );
    }

    /// Without a rule, a line that starts with a pipe is only prose.
    #[test]
    fn a_pipe_row_without_a_rule_is_a_paragraph() {
        assert_eq!(
            parse("| a | b |\n| c | d |"),
            vec![Block::Para("| a | b | | c | d |".to_owned())]
        );
    }

    /// A row wider or narrower than the header keeps every cell it has.
    #[test]
    fn a_ragged_row_keeps_its_own_cells() {
        assert_eq!(
            parse("| a | b |\n|:-|-:|\n| 1 | 2 | 3 |\n| x \\| y |"),
            vec![Block::Table {
                header: owned(&["a", "b"]),
                rows: vec![owned(&["1", "2", "3"]), owned(&["x | y"])],
            }]
        );
    }

    #[test]
    fn paired_markers_become_spans() {
        assert_eq!(
            spans("India won by **2 runs**, see `score` and *more* at [ESPN](https://espn.in/x)."),
            vec![
                Span::Text("India won by ".to_owned()),
                Span::Strong("2 runs".to_owned()),
                Span::Text(", see ".to_owned()),
                Span::Code("score".to_owned()),
                Span::Text(" and ".to_owned()),
                Span::Emph("more".to_owned()),
                Span::Text(" at ".to_owned()),
                Span::Link {
                    text: "ESPN".to_owned(),
                    url: "https://espn.in/x".to_owned(),
                },
                Span::Text(".".to_owned()),
            ]
        );
    }

    /// A marker that does not pair is text, kept as sent — arithmetic,
    /// a lone backtick, a bracket with no URL, a wildcard in a path.
    #[test]
    fn unpaired_markers_stay_text() {
        for text in [
            "2*3*4",
            "a * b * c",
            "** not strong **",
            "a lone ` backtick",
            "[just brackets] and (parens)",
            "[text](has space)",
            "src/**/*.rs",
            "snake_case_name",
        ] {
            assert_eq!(spans(text), vec![Span::Text(text.to_owned())], "{text:?}");
        }
    }

    /// Every prefix of a reply, as it streams, draws without a stray
    /// mark — no `**`, no row of pipes, no bare `#` — and the finished reply
    /// is exactly what `parse` makes of the whole.
    #[test]
    fn a_streaming_reply_never_shows_half_a_mark() {
        let reply = "# India won\n\nIndia beat Japan by **2 runs**, see `score` at [ESPN](https://espn.in/x).\n\n| | Score |\n|---|---|\n| India | 32/4 |\n| Japan | 30/3 |\n\n- **Player:** Iyer\n";
        for end in (0..=reply.len()).filter(|&i| reply.is_char_boundary(i)) {
            for block in parse_partial(&reply[..end]) {
                let texts: Vec<String> = match &block {
                    Block::Para(t) | Block::Heading(t) | Block::Note(t) => vec![t.clone()],
                    Block::List { items, .. } => items.clone(),
                    Block::Table { header, rows } => header
                        .iter()
                        .chain(rows.iter().flatten())
                        .cloned()
                        .collect(),
                    Block::Code(_) => vec![],
                };
                for text in texts {
                    let shown: String = spans(&text)
                        .into_iter()
                        .filter_map(|s| match s {
                            Span::Text(t) => Some(t),
                            _ => None,
                        })
                        .collect();
                    for mark in ["**", "`", "|", "[", "](", "#"] {
                        assert!(
                            !shown.contains(mark),
                            "{mark:?} showed at {end}: {:?}",
                            &reply[..end]
                        );
                    }
                }
            }
        }
        assert_eq!(parse_partial(reply), parse(reply));
    }

    /// An open mark reads as what it is becoming; one with nothing after it
    /// waits.
    #[test]
    fn an_open_mark_is_closed_where_the_text_stops() {
        assert_eq!(
            parse_partial("won by **2 ru"),
            vec![Block::Para("won by **2 ru**".to_owned())]
        );
        assert_eq!(
            parse_partial("won by **"),
            vec![Block::Para("won by".to_owned())]
        );
        assert_eq!(
            parse_partial("see [ESPN](https://es"),
            vec![Block::Para("see ESPN".to_owned())]
        );
    }

    /// A header waits for its rule; once the rule is there it is a table.
    #[test]
    fn a_table_appears_once_its_rule_does() {
        assert_eq!(
            parse_partial("Final:\n| | Score |\n"),
            vec![Block::Para("Final:".to_owned())]
        );
        assert!(matches!(
            parse_partial("Final:\n| | Score |\n|---|---|\n| Ind").last(),
            Some(Block::Table { rows, .. }) if rows.len() == 1
        ));
    }

    /// Inside an open fence, the text is code, as sent.
    #[test]
    fn an_open_fence_is_drawn_as_sent() {
        assert_eq!(
            parse_partial("```\n**not bold"),
            vec![Block::Code("**not bold".to_owned())]
        );
    }

    /// Markup inside a span is still only text.
    #[test]
    fn inert_markup_inside_a_span_is_still_text() {
        assert_eq!(
            spans("**<b>x</b>**"),
            vec![Span::Strong("<b>x</b>".to_owned())]
        );
    }

    /// Code is copied as sent, marks and all; an empty fence has nothing to take.
    #[test]
    fn code_is_copied_exactly_as_sent() {
        let code = "def f(s):\n    return s[::-1]  # **not bold**";
        assert_eq!(copy(&Block::Code(code.to_owned())), Some(code.to_owned()));
        assert_eq!(copy(&Block::Code(String::new())), None);
    }

    /// A table is copied as rows of tab-separated cells, each as it is drawn.
    #[test]
    fn a_table_is_copied_as_the_cells_it_draws() {
        let cells = |row: &[&str]| row.iter().map(|&c| c.to_owned()).collect::<Vec<_>>();
        let table = Block::Table {
            header: cells(&["Batter", "R"]),
            rows: vec![
                cells(&["**Iyer**", "16"]),
                cells(&["[Samson](https://x.y/s)", "9\tthen\nout"]),
                cells(&["Dube"]),
            ],
        };
        assert_eq!(
            copy(&table).as_deref(),
            Some("Batter\tR\nIyer\t16\nSamson (https://x.y/s)\t9 then out\nDube")
        );
    }

    /// One row is a sentence set as a table; prose is already selectable.
    #[test]
    fn a_single_row_table_and_prose_are_only_read() {
        let one = parse("| a | b |\n|---|---|\n| 1 | 2 |");
        assert_eq!(copy(&one[0]), None);
        for block in [
            Block::Para("p".to_owned()),
            Block::Heading("h".to_owned()),
            Block::Note("n".to_owned()),
            Block::List {
                ordered: false,
                items: vec!["i".to_owned()],
            },
        ] {
            assert_eq!(copy(&block), None);
        }
    }
}
