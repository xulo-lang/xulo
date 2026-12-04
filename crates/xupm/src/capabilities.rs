//! The `--profile` capability gate (stdlib layering decision, F8).
//!
//! A profile names the capabilities a target supplies. Host supplies every
//! capability; hostless supplies none, so only the pure modules and the pure
//! members of `std::math` remain available. The check runs before the normal
//! build: it scans the loaded package's token streams for `std::<module>`
//! paths and the `entropy` members, and reports an unavailable module or
//! member as a toolchain error, not a language diagnostic.

use std::collections::BTreeSet;
use std::path::Path;

use xulo_lexer::token::Token;

/// A build target's capability profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Every host capability: the default.
    Host,
    /// Pure modules only.
    Hostless,
}

impl Profile {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "host" => Some(Self::Host),
            "hostless" => Some(Self::Hostless),
            _ => None,
        }
    }

    fn supplies(self, capability: &str) -> bool {
        match self {
            Self::Host => matches!(
                capability,
                "clock" | "entropy" | "fs" | "io" | "net" | "os" | "process"
            ),
            Self::Hostless => false,
        }
    }
}

/// One unavailable module or member.
pub struct Unavailable {
    pub subject: String,
    pub capability: String,
}

impl Unavailable {
    /// The stable toolchain error line (no language diagnostic code).
    pub fn message(&self) -> String {
        format!(
            "capability-unavailable: {} requires the {} capability",
            self.subject, self.capability
        )
    }

    pub fn note(&self) -> String {
        format!(
            "this target does not provide the {} capability",
            self.capability
        )
    }
}

/// Check every module of the package loadable from `entry` against `profile`.
/// A load error is left to the compiler: this gate only reports capabilities.
pub fn check(entry: &Path, profile: Profile) -> Option<Unavailable> {
    let loaded = xulo_compiler::module::load(entry).ok()?;
    for module in &loaded.modules {
        let tokens = xulo_parser::tokenize(&module.source).ok()?;
        if let Some(found) = scan_tokens(&tokens, profile) {
            return Some(found);
        }
    }
    None
}

fn scan_tokens(tokens: &[xulo_lexer::token::LexedToken], profile: Profile) -> Option<Unavailable> {
    let ident = |index: usize| -> Option<&str> {
        tokens
            .get(index)
            .filter(|token| token.kind == Token::Ident)
            .map(|token| token.text.as_str())
    };
    let mut index = 0;
    while index + 2 < tokens.len() {
        if ident(index) == Some("std") && tokens[index + 1].kind == Token::DoubleColon {
            let Some(module) = ident(index + 2) else {
                index += 1;
                continue;
            };
            if let Some(caps) = xulo_semantic::std_module_capabilities(module) {
                if let Some(capability) = caps
                    .required
                    .into_iter()
                    .find(|capability| !profile.supplies(capability))
                {
                    return Some(Unavailable {
                        subject: format!("std::{module}"),
                        capability,
                    });
                }
                // `std::math::random` and `random_int` need `entropy`. A use
                // group (`use std::math::{random}`) keeps the tokens between
                // the module and the next `;`, so look ahead for an explicit
                // member name; a glob is left to the checker's face.
                if module == "math" {
                    let mut cursor = index + 3;
                    while cursor < tokens.len() && tokens[cursor].kind != Token::Semicolon {
                        if tokens[cursor].kind == Token::Star {
                            break;
                        }
                        if let Some(member) = ident(cursor)
                            && let Some(capability) =
                                xulo_semantic::std_member_capability("math", member)
                            && !profile.supplies(&capability)
                        {
                            return Some(Unavailable {
                                subject: format!("std::math::{member}"),
                                capability,
                            });
                        }
                        cursor += 1;
                    }
                }
            }
        }
        index += 1;
    }
    None
}

/// The capabilities a profile supplies, for diagnostics and tests.
pub fn supplied(profile: Profile) -> BTreeSet<&'static str> {
    const HOST: [&str; 7] = ["clock", "entropy", "fs", "io", "net", "os", "process"];
    match profile {
        Profile::Host => HOST.into_iter().collect(),
        Profile::Hostless => BTreeSet::new(),
    }
}
