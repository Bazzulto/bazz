//! Modifiers: the words before a declaration, such as `public`, `static`
//! or `readonly`.
//!
//! Entry points: `modifiers` reads them, `check_modifiers` reports the ones
//! that do not fit what follows. Why read them before knowing what they
//! belong to? `public static` can start a field or a method, and only the
//! token after the modifiers tells. The rules come from spec chapter 6.

use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Keyword, TokenKind};

/// The modifiers written before a declaration, before the parser knows
/// what they belong to. Each one keeps its span, so an error can point at
/// the very word.
#[derive(Default)]
pub(super) struct Modifiers {
    pub(super) visibility: Option<Visibility>,
    pub(super) is_static: Option<Span>,
    pub(super) is_abstract: Option<Span>,
    pub(super) is_override: Option<Span>,
    pub(super) is_readonly: Option<Span>,
}

/// Which modifiers a kind of declaration accepts. Visibility is a separate
/// flag because the four visibility words are accepted or refused together.
pub(super) struct Allowed {
    pub(super) what: &'static str,
    pub(super) visibility: bool,
    pub(super) is_static: bool,
    pub(super) is_abstract: bool,
    pub(super) is_override: bool,
    pub(super) is_readonly: bool,
}

impl Allowed {
    pub(super) const NOTHING: Allowed = Allowed {
        what: "a statement",
        visibility: false,
        is_static: false,
        is_abstract: false,
        is_override: false,
        is_readonly: false,
    };
}

/// Whether a function must have a body, or must not. The text is the help
/// line for when the rule is broken.
#[derive(Clone, Copy)]
pub(super) enum Body {
    Required(&'static str),
    Forbidden(&'static str),
}

impl<'source> Parser<'source> {
    /// Reads the modifier words in front of a declaration.
    ///
    /// They may come in any order, but a declaration reads best when every
    /// one follows the same order: visibility, `static`, `abstract`,
    /// `override`, `readonly`. Any other order is warning W0007, with the
    /// words in that order to copy. A repeated word, or a second
    /// visibility, is E0053: it says nothing new and is most likely a slip.
    pub(super) fn modifiers(&mut self) -> Modifiers {
        let mut modifiers = Modifiers::default();
        // Each modifier read, with its place in the usual order, so the
        // order can be checked once all of them are read.
        let mut written: Vec<(u8, Span)> = Vec::new();
        loop {
            let token = self.peek();
            let visibility = match token.kind {
                TokenKind::Keyword(Keyword::Private) => Some(VisibilityKind::Private),
                TokenKind::Keyword(Keyword::Protected) => Some(VisibilityKind::Protected),
                TokenKind::Keyword(Keyword::Internal) => Some(VisibilityKind::Internal),
                TokenKind::Keyword(Keyword::Public) => Some(VisibilityKind::Public),
                _ => None,
            };
            if let Some(kind) = visibility {
                self.advance();
                if let Some(first) = modifiers.visibility {
                    let first = first.span.text(self.source).to_string();
                    let second = token.span.text(self.source);
                    self.error(
                        Diagnostic::error(
                            "E0053",
                            format!("`{first}` and `{second}` are both written here"),
                            token.span,
                            "a declaration has only one visibility",
                        )
                        .with_help("keep one of them"),
                    );
                } else {
                    modifiers.visibility = Some(Visibility {
                        kind,
                        span: token.span,
                    });
                    written.push((0, token.span));
                }
                continue;
            }
            let (rank, slot) = match token.kind {
                TokenKind::Keyword(Keyword::Static) => (1, &mut modifiers.is_static),
                TokenKind::Keyword(Keyword::Abstract) => (2, &mut modifiers.is_abstract),
                TokenKind::Keyword(Keyword::Override) => (3, &mut modifiers.is_override),
                TokenKind::Keyword(Keyword::Readonly) => (4, &mut modifiers.is_readonly),
                _ => break,
            };
            let repeated = slot.is_some();
            *slot = Some(token.span);
            self.advance();
            if repeated {
                let word = token.span.text(self.source);
                self.error(
                    Diagnostic::error(
                        "E0053",
                        format!("`{word}` is written twice"),
                        token.span,
                        "this repeats it",
                    )
                    .with_help(format!("remove the second `{word}`")),
                );
            } else {
                written.push((rank, token.span));
            }
        }
        self.check_modifier_order(&written);
        modifiers
    }

    /// W0007: the modifiers are not in the usual order. `written` holds
    /// each one with its place in that order, as they were read.
    fn check_modifier_order(&mut self, written: &[(u8, Span)]) {
        if written.windows(2).all(|pair| pair[0].0 <= pair[1].0) {
            return;
        }
        let mut sorted = written.to_vec();
        sorted.sort_by_key(|(rank, _)| *rank);
        let words: Vec<&str> = sorted
            .iter()
            .map(|(_, span)| span.text(self.source))
            .collect();
        let span = written[0].1.merge(written[written.len() - 1].1);
        self.error(
            Diagnostic::warning(
                "W0007",
                "the modifiers are not in the usual order",
                span,
                "the order is visibility, static, abstract, override, readonly",
            )
            .with_help(format!("write `{}`", words.join(" "))),
        );
    }

    /// Reports each modifier that does not apply to this declaration (E0053).
    /// The modifier is then ignored, and parsing goes on.
    pub(super) fn check_modifiers(&mut self, modifiers: &Modifiers, allowed: Allowed) {
        if let Some(visibility) = modifiers.visibility.filter(|_| !allowed.visibility) {
            let reason = match allowed.what {
                "a statement" => "visibility applies to declarations, not to statements",
                _ => "visibility does not apply here",
            };
            self.modifier_error(visibility.span, allowed.what, reason);
        }
        let others = [
            (
                modifiers.is_static,
                allowed.is_static,
                "only fields and methods can be static",
            ),
            (
                modifiers.is_abstract,
                allowed.is_abstract,
                "only classes and methods can be abstract",
            ),
            (
                modifiers.is_override,
                allowed.is_override,
                "only methods can override",
            ),
            (
                modifiers.is_readonly,
                allowed.is_readonly,
                "only fields can be readonly",
            ),
        ];
        for (written, accepted, reason) in others {
            if let Some(span) = written.filter(|_| !accepted) {
                self.modifier_error(span, allowed.what, reason);
            }
        }
    }

    pub(super) fn modifier_error(&mut self, span: Span, what: &str, reason: &str) {
        let word = span.text(self.source);
        self.error(
            Diagnostic::error(
                "E0053",
                format!("`{word}` does not apply to {what}"),
                span,
                reason,
            )
            .with_help(format!("remove `{word}`")),
        );
    }
}
