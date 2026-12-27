//! Syntax colours for the snippets of the results. The preview's editor
//! colours its own text with the same grammars and palette.

use std::ops::Range;
use std::str::FromStr;
use std::sync::LazyLock;

use nsh_core::prelude::*;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

use super::ui::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Comment,
    Keyword,
    String,
    Number,
    Title,
    Attribute,
    BuiltIn,
}

impl Token {
    fn color(self) -> AdaptiveColor {
        let (light, dark) = match self {
            Token::Comment => (0x6e7781, 0x7d7a72),
            Token::Keyword => (0x8250df, 0xc4a7ff),
            Token::String => (0x116329, 0x9fd68a),
            Token::Number => (0x953800, 0xf5b27a),
            Token::Title => (0x0550ae, 0x82b8ff),
            Token::Attribute => (0x7d4e00, 0xf0c674),
            Token::BuiltIn => (0x0a7285, 0x6fd3d8),
        };
        AdaptiveColor::new(rgb(light), rgb(dark))
    }
}

/// The coloured byte ranges of one line, in order.
pub type LineTokens = Vec<(Range<usize>, Token)>;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// Unpack the grammars before the first results need them.
pub fn warm_up() {
    LazyLock::force(&SYNTAXES);
    LazyLock::force(&SCOPES);
}

/// What the scopes that start with these names are. A more particular name
/// comes before the one it starts with.
static SCOPES: LazyLock<Vec<(Scope, Option<Token>)>> = LazyLock::new(|| {
    [
        ("comment", Some(Token::Comment)),
        ("string", Some(Token::String)),
        ("constant.character", Some(Token::String)),
        ("constant", Some(Token::Number)),
        ("keyword.operator.word", Some(Token::Keyword)),
        ("keyword.operator", None),
        ("keyword", Some(Token::Keyword)),
        ("storage", Some(Token::Keyword)),
        ("variable.language", Some(Token::Keyword)),
        ("variable.function", Some(Token::Title)),
        ("entity.name.tag", Some(Token::BuiltIn)),
        ("entity.name", Some(Token::Title)),
        ("entity.other.attribute-name", Some(Token::Attribute)),
        ("support.type.property-name", Some(Token::Attribute)),
        ("support.function", Some(Token::Title)),
        ("support", Some(Token::BuiltIn)),
        ("markup.heading", Some(Token::Title)),
        ("markup.raw", Some(Token::String)),
    ]
    .into_iter()
    .map(|(name, token)| (Scope::from_str(name).expect("a scope name"), token))
    .collect()
});

/// The innermost scope with a colour of its own decides.
fn token(stack: &ScopeStack) -> Option<Token> {
    stack.as_slice().iter().rev().find_map(|scope| {
        SCOPES
            .iter()
            .find(|(prefix, _)| prefix.is_prefix_of(*scope))
            .map(|(_, token)| *token)
    })?
}

fn syntax(path: &str, language: Option<&str>) -> Option<&'static SyntaxReference> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit('.').next().unwrap_or(name);
    SYNTAXES
        .find_syntax_by_extension(name)
        .or_else(|| SYNTAXES.find_syntax_by_extension(extension))
        .or_else(|| SYNTAXES.find_syntax_by_name(language?))
}

/// The tokens of each of `lines`, consecutive lines of the file at `path`.
pub fn highlight(path: &str, language: Option<&str>, lines: &[&str]) -> Vec<LineTokens> {
    let Some(syntax) = syntax(path, language) else {
        return vec![Vec::new(); lines.len()];
    };
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    lines
        .iter()
        .map(|line| {
            let with_newline = format!("{line}\n");
            let Ok(parsed) = state.parse_line(&with_newline, &SYNTAXES) else {
                return Vec::new();
            };
            let mut tokens: LineTokens = Vec::new();
            let mut from = 0;
            let mut add = |range: Range<usize>, stack: &ScopeStack| {
                if range.is_empty() {
                    return;
                }
                let Some(token) = token(stack) else { return };
                match tokens.last_mut() {
                    Some((last, same)) if *same == token && last.end == range.start => {
                        last.end = range.end
                    }
                    _ => tokens.push((range, token)),
                }
            };
            for (at, op) in &parsed {
                let at = (*at).min(line.len());
                add(from..at, &stack);
                from = at;
                if stack.apply(op).is_err() {
                    break;
                }
            }
            add(from..line.len(), &stack);
            tokens
        })
        .collect()
}

/// A stretch of a line drawn in one style.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    range: Range<usize>,
    token: Option<Token>,
    matched: bool,
}

/// `length` bytes cut wherever the tokens or the matches begin or end.
fn runs(length: usize, tokens: &[(Range<usize>, Token)], matches: &[Range<usize>]) -> Vec<Run> {
    let mut cuts: Vec<usize> = tokens
        .iter()
        .map(|(range, _)| range)
        .chain(matches)
        .flat_map(|range| [range.start.min(length), range.end.min(length)])
        .chain([0, length])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let within = |range: &Range<usize>, at: usize| range.contains(&at);
    cuts.windows(2)
        .map(|cut| Run {
            range: cut[0]..cut[1],
            token: tokens
                .iter()
                .find(|(range, _)| within(range, cut[0]))
                .map(|(_, token)| *token),
            matched: matches.iter().any(|range| within(range, cut[0])),
        })
        .collect()
}

/// A line of code with its syntax colours and search matches.
pub fn code_line(line: &str, tokens: &[(Range<usize>, Token)], matches: &[Range<usize>]) -> Text {
    if line.is_empty() {
        return text(" ");
    }
    let spans = runs(line.len(), tokens, matches).into_iter().map(|run| {
        let mut span = text(line[run.range].to_string());
        if let Some(token) = run.token {
            span = span.text_color(token.color());
            if token == Token::Comment {
                span = span.italic();
            }
        }
        if run.matched {
            span = span.bg(theme::matched()).font_weight(FontWeight::SEMIBOLD);
        }
        span
    });
    text("").children(spans.collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens_of(path: &str, language: &str, lines: &[&str]) -> Vec<Vec<(String, Token)>> {
        let all = highlight(path, Some(language), lines);
        all.into_iter()
            .zip(lines)
            .map(|(tokens, line)| {
                tokens
                    .into_iter()
                    .map(|(range, token)| (line[range].to_string(), token))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn keywords_strings_and_comments_get_their_colours() {
        let lines = tokens_of("src/main.rs", "Rust", &["let a = \"b\"; // c"]);
        assert!(lines[0].contains(&("let".into(), Token::Keyword)));
        assert!(lines[0].contains(&("\"b\"".into(), Token::String)));
        assert!(lines[0].contains(&("// c".into(), Token::Comment)));
    }

    #[test]
    fn a_line_is_coloured_by_what_the_lines_before_it_opened() {
        let lines = tokens_of("a.rs", "Rust", &["/* open", "still a comment */ fn f() {}"]);
        assert_eq!(lines[1][0], ("still a comment */".into(), Token::Comment));
        assert!(lines[1].contains(&("fn".into(), Token::Keyword)));
    }

    #[test]
    fn the_languages_searched_most_have_a_grammar() {
        for (path, line) in [
            ("a.cs", "public class A {}"),
            ("a.ts", "const a = 1;"),
            ("a.tsx", "const a = 1;"),
            ("a.py", "def f(): pass"),
            ("a.go", "func f() {}"),
            ("a.java", "class A {}"),
            ("a.kt", "fun f() {}"),
            ("a.swift", "func f() {}"),
            ("a.json", "{\"a\": 1}"),
            ("a.yaml", "a: 1"),
            ("a.toml", "a = 1"),
            ("a.sql", "SELECT 1"),
            ("a.proto", "message A {}"),
            ("a.graphql", "query A { b }"),
            ("Dockerfile", "FROM a"),
            ("Makefile", "a: b"),
            ("CMakeLists.txt", "if(A)"),
        ] {
            assert!(!highlight(path, None, &[line])[0].is_empty(), "{path}");
        }
    }

    #[test]
    fn unknown_files_have_no_colours() {
        assert_eq!(highlight("a.unknown-kind", None, &["let a"]), [vec![]]);
    }

    #[test]
    fn a_match_inside_a_token_splits_it() {
        let cut = runs(6, &[(0..6, Token::String)], std::slice::from_ref(&(2..4)));
        let shape: Vec<_> = cut
            .into_iter()
            .map(|run| (run.range, run.token, run.matched))
            .collect();
        assert_eq!(
            shape,
            [
                (0..2, Some(Token::String), false),
                (2..4, Some(Token::String), true),
                (4..6, Some(Token::String), false),
            ]
        );
    }
}
