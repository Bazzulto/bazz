//! Constants: `const MAX = 3`, whose value must be known at compile time
//! (spec chapter 4, E0033).
//!
//! Entry points: `Checker::constants` (every top-level and class
//! constant), `Checker::constant_type` (one, on demand) and
//! `Checker::check_constant` (a constant in a block, where it is).
//!
//! A constant may use another one declared further down, or in another
//! file: `const MAX_SIZE = 64 * KB`. So a constant is checked the first
//! time something needs its type, and remembered. A constant that needs
//! itself, through others (`const A = B`, `const B = A`), never gets a
//! value: that is E0033 too.
//!
//! "Known at compile time" means built only from literals, other
//! constants and operators, and strings whose interpolations are all of
//! these. A call, even `Int.Parse("1")`, runs only while the program runs.

use bazz_syntax::ast::{self, BinaryOperator, Expression, ExpressionKind, StringPart};
use bazz_syntax::diagnostic::Diagnostic;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::report::Place;
use super::Checker;

impl Checker<'_> {
    /// Checks every top-level and class constant, in any order: each one
    /// checks the constants it uses first.
    pub(crate) fn constants(&mut self) {
        let mut symbols: Vec<SymbolId> = self.tables.constants.keys().copied().collect();
        symbols.sort();
        for symbol in symbols {
            self.constant_type(symbol);
        }
    }

    /// The type of a top-level or class constant, checking it the first
    /// time it is asked for.
    pub(crate) fn constant_type(&mut self, symbol: SymbolId) -> TypeId {
        if let Some(&ty) = self.context.program.symbol_types.get(&symbol) {
            return ty;
        }
        let (file, constant) = self.tables.constants[&symbol];
        if !self.tables.constants_in_progress.insert(symbol) {
            let name = self.name_of(symbol).to_string();
            let saved = self.file;
            self.enter(file);
            self.report(
                Diagnostic::error(
                    "E0033",
                    format!("the value of `{name}` is not known at compile time"),
                    constant.value.span,
                    format!("`{name}` needs its own value to be computed"),
                )
                .with_help(
                    "give one of these constants a value that does not depend on the others",
                ),
            );
            self.enter(saved);
            let unknown = self.common.unknown;
            self.context.program.symbol_types.insert(symbol, unknown);
            return unknown;
        }
        // Check it where it is declared: its file, and its class, if any.
        let saved = (self.file, self.class, self.is_static, self.statement);
        self.enter(file);
        let parent = self.context.program.symbol(symbol).parent;
        self.class = parent.filter(|&parent| self.context.program.class_info(parent).is_some());
        self.is_static = true;
        self.statement = constant.span;
        let ty = self.check_constant(constant);
        let (file, class, is_static, statement) = saved;
        self.enter(file);
        self.class = class;
        self.is_static = is_static;
        self.statement = statement;
        ty
    }

    /// Checks one constant and records its type.
    pub(crate) fn check_constant(&mut self, constant: &ast::Const) -> TypeId {
        let declared = constant.ty.as_ref().map(|ty| self.written(ty));
        let found = self.expression(&constant.value, declared);
        let name = self.text(constant.name);
        if !self.compile_time(&constant.value) {
            self.report(
                Diagnostic::error(
                    "E0033",
                    format!("the value of `{name}` is not known at compile time"),
                    constant.value.span,
                    "this runs only while the program runs",
                )
                .with_help("use literals and other constants, or a `static readonly` field in a class for a computed value"),
            );
        }
        let ty = match declared {
            Some(declared) => {
                self.expect(found, declared, &constant.value, Place::Variable(name));
                declared
            }
            None if self.get(found) == Type::Null => {
                let help = format!("write the type: `const {name}: String? = null`");
                self.cannot_infer_value(constant.value.span, "`null`", &help);
                self.common.unknown
            }
            None => found,
        };
        self.set_symbol_type(constant.name, ty);
        ty
    }

    /// Is `value` built only from literals, constants and operators?
    pub(crate) fn compile_time(&self, value: &Expression) -> bool {
        let is_constant = |span| {
            self.symbol_at(span).is_some_and(|symbol| {
                matches!(self.context.program.symbol(symbol).kind, SymbolKind::Const)
            })
        };
        match &value.kind {
            ExpressionKind::Integer(_)
            | ExpressionKind::Float(_)
            | ExpressionKind::Char(_)
            | ExpressionKind::Bool(_)
            | ExpressionKind::Error => true,
            // `"v{MAJOR}.{MINOR}"`: the text of constants is known too.
            ExpressionKind::String(parts) => parts.iter().all(|part| match part {
                StringPart::Text { .. } => true,
                StringPart::Interpolation(inner) => self.compile_time(inner),
            }),
            ExpressionKind::Name => is_constant(value.span),
            ExpressionKind::Member { name, .. } => is_constant(*name),
            ExpressionKind::Unary { operator, operand } => {
                *operator != ast::UnaryOperator::Typeof && self.compile_time(operand)
            }
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => {
                *operator != BinaryOperator::Range
                    && self.compile_time(left)
                    && self.compile_time(right)
            }
            ExpressionKind::Parenthesized(inner) => self.compile_time(inner),
            _ => false,
        }
    }
}
