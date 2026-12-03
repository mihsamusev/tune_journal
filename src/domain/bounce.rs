//! Bounces: audio files in a project folder whose names follow a bounce pattern (design 4).
//!
//! A pattern is literal text with two placeholders, matched case-insensitively against a whole file
//! name: `{version}` (one or more digits, required once) and `{name}` (any non-empty text, optional,
//! at most once). Parsed by hand: the language is too small to need a regex crate.

use std::cmp::Ordering;
use std::fmt;

use jiff::Timestamp;

/// The patterns used when the config lists none: the current convention first, then older ones
/// found in the vault.
pub const DEFAULT_PATTERNS: [&str; 3] = [
    "{name} v{version}.mp3",
    "{name}_v{version}.mp3",
    "{name} (wip v{version}).mp3",
];

/// [`DEFAULT_PATTERNS`], parsed. They are known to be valid (a test checks all three survive).
pub fn default_patterns() -> Vec<BouncePattern> {
    DEFAULT_PATTERNS
        .iter()
        .filter_map(|text| BouncePattern::parse(text).ok())
        .collect()
}

/// A parsed bounce pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BouncePattern {
    text: String,
    tokens: Vec<Token>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// Literal text, lowercased for case-insensitive matching.
    Literal(Vec<char>),
    Placeholder(Placeholder),
}

/// A pattern placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placeholder {
    /// `{name}`: any non-empty text.
    Name,
    /// `{version}`: digits.
    Version,
}

impl fmt::Display for Placeholder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "{name}",
            Self::Version => "{version}",
        })
    }
}

impl BouncePattern {
    /// Parses `text`, checking the placeholder rules.
    pub fn parse(text: &str) -> Result<Self, PatternError> {
        let error = |problem| PatternError {
            pattern: text.to_owned(),
            problem,
        };
        let mut tokens = Vec::new();
        let mut literal = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            literal.extend(lowercase(rest.get(..open).unwrap_or_default()));
            let after = rest.get(open + 1..).unwrap_or_default();
            let close = after.find('}').ok_or(error(PatternProblem::Unclosed))?;
            let placeholder = match after.get(..close).unwrap_or_default() {
                "name" => Placeholder::Name,
                "version" => Placeholder::Version,
                other => return Err(error(PatternProblem::Unknown(other.to_owned()))),
            };
            if literal.is_empty() {
                if tokens
                    .last()
                    .is_some_and(|last| !matches!(last, Token::Literal(_)))
                {
                    return Err(error(PatternProblem::Adjacent));
                }
            } else {
                tokens.push(Token::Literal(std::mem::take(&mut literal)));
            }
            let token = Token::Placeholder(placeholder);
            if tokens.contains(&token) {
                return Err(error(PatternProblem::Repeated(placeholder)));
            }
            tokens.push(token);
            rest = after.get(close + 1..).unwrap_or_default();
        }
        literal.extend(lowercase(rest));
        if !literal.is_empty() {
            tokens.push(Token::Literal(literal));
        }
        if !tokens.contains(&Token::Placeholder(Placeholder::Version)) {
            return Err(error(PatternProblem::NoVersion));
        }
        Ok(Self {
            text: text.to_owned(),
            tokens,
        })
    }

    /// The version number if `file_name` follows this pattern.
    pub fn version_of(&self, file_name: &str) -> Option<u32> {
        let input: Vec<char> = lowercase(file_name).collect();
        match_tokens(&self.tokens, &input, None)
    }
}

impl fmt::Display for BouncePattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

fn lowercase(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().flat_map(char::to_lowercase)
}

/// Matches `tokens` against all of `input`. `{name}` tries the longest text first, so with several
/// candidate versions in a name the last one counts ("a v2 v3.mp3" is version 3).
fn match_tokens(tokens: &[Token], input: &[char], version: Option<u32>) -> Option<u32> {
    let Some((token, rest)) = tokens.split_first() else {
        return if input.is_empty() { version } else { None };
    };
    match token {
        Token::Literal(literal) => input
            .strip_prefix(literal.as_slice())
            .and_then(|input| match_tokens(rest, input, version)),
        Token::Placeholder(Placeholder::Name) => (1..=input.len()).rev().find_map(|end| {
            let after = input.get(end..)?;
            match_tokens(rest, after, version)
        }),
        Token::Placeholder(Placeholder::Version) => {
            let digits = input.iter().take_while(|c| c.is_ascii_digit()).count();
            (1..=digits).rev().find_map(|end| {
                let number: String = input.get(..end)?.iter().collect();
                // A number too big for u32 is not a version.
                let parsed = number.parse().ok()?;
                match_tokens(rest, input.get(end..)?, Some(parsed))
            })
        }
    }
}

/// A pattern that breaks the placeholder rules.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("bounce pattern {pattern:?}: {problem}")]
pub struct PatternError {
    /// The pattern as written.
    pub pattern: String,
    /// What is wrong with it.
    pub problem: PatternProblem,
}

/// What is wrong with a pattern.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatternProblem {
    /// No `{version}`: bounces could not be ordered.
    #[error("needs {{version}}")]
    NoVersion,
    /// A placeholder appears twice.
    #[error("{0} appears more than once")]
    Repeated(Placeholder),
    /// Two placeholders touch, so where one ends is ambiguous.
    #[error("placeholders need text between them")]
    Adjacent,
    /// A `{` without a `}`.
    #[error("a {{ is not closed")]
    Unclosed,
    /// Something other than `{name}` or `{version}` in braces.
    #[error("unknown placeholder {{{0}}}; use {{name}} or {{version}}")]
    Unknown(String),
}

/// The version of `file_name` under the first pattern it follows; `None` if it is not a bounce.
pub fn bounce_version(patterns: &[BouncePattern], file_name: &str) -> Option<u32> {
    patterns
        .iter()
        .find_map(|pattern| pattern.version_of(file_name))
}

/// A bounce found in a project folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bounce {
    /// The file name, inside the project folder.
    pub file_name: String,
    /// Its version number.
    pub version: u32,
    /// Its modification time, if known.
    pub modified: Option<Timestamp>,
}

impl Bounce {
    /// Newest first: highest version, ties broken by newer modification time, then name.
    pub fn newest_first(a: &Self, b: &Self) -> Ordering {
        (b.version, b.modified)
            .cmp(&(a.version, a.modified))
            .then_with(|| a.file_name.cmp(&b.file_name))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn defaults() -> Vec<BouncePattern> {
        let patterns = default_patterns();
        assert_eq!(
            patterns.len(),
            DEFAULT_PATTERNS.len(),
            "a default pattern is invalid"
        );
        patterns
    }

    #[test]
    fn default_patterns_match_the_vaults_naming() {
        let cases = [
            ("orc clouds v5.mp3", Some(5)),
            ("mixanite - all the time v4.mp3", Some(4)),
            ("ina secta 20-05-25 v1.mp3", Some(1)),
            ("talk_about_it_v3.mp3", Some(3)),
            ("mixanite - orc clouds (wip v4).mp3", Some(4)),
            ("Orc Clouds V12.MP3", Some(12)),
            ("all the time v1 v2.mp3", Some(2)),
            ("orc clouds 1.mp3", None),
            ("pickpocket operation2.mp3", None),
            ("orc clouds v5.wav", None),
            (" v5.mp3", None),
            ("v5.mp3", None),
            ("orc clouds v.mp3", None),
            ("orc clouds v99999999999.mp3", None),
        ];
        let patterns = defaults();
        for (file, version) in cases {
            assert_eq!(bounce_version(&patterns, file), version, "{file:?}");
        }
    }

    #[test]
    fn name_is_optional() {
        let pattern = BouncePattern::parse("master {version}.wav").unwrap();
        assert_eq!(pattern.version_of("Master 3.wav"), Some(3));
        assert_eq!(pattern.version_of("x master 3.wav"), None);
    }

    #[test]
    fn broken_patterns_say_what_is_wrong() {
        let cases = [
            ("{name}.mp3", PatternProblem::NoVersion),
            (
                "{version} {version}.mp3",
                PatternProblem::Repeated(Placeholder::Version),
            ),
            (
                "{name} {name} v{version}",
                PatternProblem::Repeated(Placeholder::Name),
            ),
            ("{name}{version}.mp3", PatternProblem::Adjacent),
            (
                "{name v{version}.mp3",
                PatternProblem::Unknown("name v{version".to_owned()),
            ),
            ("{name} v{version.mp3", PatternProblem::Unclosed),
            (
                "{take} v{version}.mp3",
                PatternProblem::Unknown("take".to_owned()),
            ),
        ];
        for (text, problem) in cases {
            assert_eq!(
                BouncePattern::parse(text).unwrap_err().problem,
                problem,
                "{text:?}"
            );
        }
    }

    #[test]
    fn newest_first_orders_by_version_then_date() {
        let bounce = |file_name: &str, version, second: Option<i64>| Bounce {
            file_name: file_name.to_owned(),
            version,
            modified: second.map(|second| Timestamp::from_second(second).unwrap()),
        };
        let mut bounces = [
            bounce("a v1.mp3", 1, Some(500)),
            bounce("a (wip v2).mp3", 2, Some(100)),
            bounce("a v2.mp3", 2, Some(200)),
            bounce("a_v2.mp3", 2, None),
        ];
        bounces.sort_by(Bounce::newest_first);
        let names: Vec<_> = bounces.iter().map(|b| b.file_name.as_str()).collect();
        assert_eq!(
            names,
            ["a v2.mp3", "a (wip v2).mp3", "a_v2.mp3", "a v1.mp3"]
        );
    }

    proptest! {
        /// Whatever name and version a file is given under the default convention, the version is
        /// read back.
        #[test]
        fn any_name_and_version_round_trips(name in "[a-zA-Z0-9 _()-]{1,30}", version in 0u32..100_000) {
            let file = format!("{name} v{version}.mp3");
            prop_assert_eq!(bounce_version(&defaults(), &file), Some(version));
        }

        /// Parsing never panics, whatever is typed into the config.
        #[test]
        fn parse_never_panics(text in "\\PC{0,40}") {
            let _parsed = BouncePattern::parse(&text);
        }
    }
}
