//! Enums (spec chapter 6, "Enums"): the values they number, and the
//! bodies of their methods.
//!
//! Entry points: `Checker::enums`, which checks the written values, and
//! `Checker::enum_bodies`, which checks the methods.
//!
//! An enum is backed by Int. A value with no `= ...` takes the number
//! after the one before it, starting at 0, as in C#; a written one must
//! be an Int the compiler can read, like a constant (E0033), because the
//! numbers are part of the type and fixed before the program runs.

use bazz_syntax::ast;
use bazz_syntax::diagnostic::Diagnostic;

use crate::symbols::SymbolId;

use super::report::Place;
use super::Checker;

impl Checker<'_> {
    /// The written values of every enum: Ints known at compile time.
    pub(crate) fn enums(&mut self) {
        let mut enums: Vec<_> = self
            .tables
            .enums
            .iter()
            .map(|(&symbol, &(file, declaration))| (symbol, file, declaration))
            .collect();
        enums.sort_by_key(|&(symbol, _, _)| symbol);
        for (symbol, file, declaration) in enums {
            self.enter(file);
            self.class = Some(symbol);
            self.is_static = true;
            for value in declaration
                .values
                .iter()
                .filter_map(|value| value.value.as_ref())
            {
                self.statement = value.span;
                let int = self.common.int;
                let found = self.expression(value, Some(int));
                self.expect(found, int, value, Place::Element);
                if !self.compile_time(value) {
                    let name = self.name_of(symbol).to_string();
                    self.report(
                        Diagnostic::error(
                            "E0033",
                            format!(
                                "the value of `{}` is not known at compile time",
                                self.text(value.span)
                            ),
                            value.span,
                            "this runs only while the program runs",
                        )
                        .with_help(format!(
                            "give each value of {name} an Int literal or a constant"
                        )),
                    );
                }
            }
        }
        self.class = None;
        self.is_static = false;
    }

    /// The methods of an enum. Inside one, `this` is the value the method
    /// was called on: in `Color.Red.ToHex()`, `Color.Red`.
    pub(crate) fn enum_bodies(&mut self, declaration: &ast::Enum) {
        let owner: Option<SymbolId> = self.symbol_at(declaration.name);
        self.class = owner;
        for method in &declaration.methods {
            self.is_static = method.is_static;
            self.function(method);
        }
        self.class = None;
        self.is_static = false;
    }
}
