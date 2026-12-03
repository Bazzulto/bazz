//! Expressions to instructions: everything that computes a value.
//!
//! Entry points: `Compiler::expression`, which leaves the value of an
//! expression on top of the stack, and `Compiler::call`.
//!
//! Operands are compiled first, left to right, then the instruction that
//! uses them: `a + b` is `a`, `b`, `Binary Add`. `&&` and `||` are the
//! exception, since they stop early: the right side is jumped over when
//! the left side already decides the result.

use bazz_check::symbols::{SymbolId, SymbolKind};
use bazz_check::types::{Number, Type};
use bazz_syntax::ast::{
    BinaryOperator, Expression, ExpressionKind, LambdaBody, Pattern, StringPart, UnaryOperator,
};
use bazz_syntax::span::Span;

use super::{Body, Compiler, Scope};
use crate::value::Value;
use crate::vm::bytecode::{CallInfo, CallTarget, MemberInfo, NewInfo, Op, Owner, Piece, StoreAs};
use crate::vm::numbers::coerce_to;
use crate::vm::Code;

impl<'a, 'i> Compiler<'a, 'i> {
    /// Leaves the value of `expression` on the stack. A number takes the
    /// type the checker gave the expression: `200` where a Byte is
    /// expected is a Byte (`Op::Coerce`).
    pub(super) fn expression(&mut self, expression: &'a Expression) {
        self.set_at(expression.span);
        let ty = self.type_at(expression.span);
        match &expression.kind {
            // A literal is converted now, unless a type parameter decides.
            ExpressionKind::Integer(value) if !self.mentions_parameter(ty) => {
                let value = match self.type_of(ty) {
                    &Type::Sized(number) if number != Number::Float32 => {
                        Value::Sized(number, *value)
                    }
                    _ => Value::Int(*value as i64),
                };
                self.constant_value(value, ty);
            }
            ExpressionKind::Float(value) if !self.mentions_parameter(ty) => {
                self.constant_value(Value::Float(*value), ty);
            }
            _ => {
                self.compute(expression);
                if self.coerces(ty) {
                    self.emit(Op::Coerce(ty));
                }
            }
        }
    }

    /// Pushes a literal's value, converted to the literal's type.
    fn constant_value(&mut self, value: Value, ty: bazz_check::types::TypeId) {
        let target = self.type_of(self.program.types.non_null(ty));
        self.emit(Op::Push(coerce_to(value, target)));
    }

    /// Is `ty` a type parameter, or `T?`: a type only the running code
    /// knows?
    fn mentions_parameter(&self, ty: bazz_check::types::TypeId) -> bool {
        let ty = self.program.types.non_null(ty);
        matches!(self.type_of(ty), Type::Parameter(_))
    }

    fn compute(&mut self, expression: &'a Expression) {
        let span = expression.span;
        match &expression.kind {
            &ExpressionKind::Integer(value) => {
                self.emit(Op::Integer(value, self.type_at(span)));
            }
            &ExpressionKind::Float(value) => {
                self.emit(Op::Push(Value::Float(value)));
            }
            &ExpressionKind::Char(value) => {
                self.emit(Op::Push(Value::Char(value)));
            }
            &ExpressionKind::Bool(value) => {
                self.emit(Op::Push(Value::Bool(value)));
            }
            ExpressionKind::Null => {
                self.emit(Op::Push(Value::Null));
            }
            ExpressionKind::String(parts) => {
                let mut pieces = Vec::new();
                for part in parts {
                    match part {
                        StringPart::Text { value, .. } => {
                            pieces.push(Piece::Text(value.as_str().into()))
                        }
                        StringPart::Interpolation(inner) => {
                            self.expression(inner);
                            self.emit(Op::ToText(inner.span));
                            pieces.push(Piece::Value);
                        }
                    }
                }
                self.emit(Op::Concat(pieces.into()));
            }
            ExpressionKind::Name => self.name(span),
            ExpressionKind::This => {
                self.emit(Op::This);
            }
            ExpressionKind::Base => unreachable!("`base` is always followed by `.` or `(`"),
            ExpressionKind::Unary { operator, operand } => match operator {
                UnaryOperator::Typeof => self.type_of_operand(operand),
                UnaryOperator::Not => {
                    self.expression(operand);
                    self.emit(Op::Not);
                }
                UnaryOperator::Negate => {
                    self.expression(operand);
                    self.emit(Op::Negate(span));
                }
            },
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => {
                self.expression(left);
                let stop = match operator {
                    BinaryOperator::And => Some(self.emit(Op::JumpIfFalseOrPop(0))),
                    BinaryOperator::Or => Some(self.emit(Op::JumpIfTrueOrPop(0))),
                    _ => None,
                };
                self.expression(right);
                match stop {
                    // `a && b` is `b` once `a` is true. Which of the two
                    // ran is known only when it runs, so what comes after
                    // points at the whole `a && b` (see `join`).
                    Some(stop) => {
                        self.patch(stop);
                        self.join(span);
                    }
                    None => {
                        self.emit(Op::Binary(*operator, span));
                    }
                }
            }
            ExpressionKind::Call { .. } => self.call(expression, false),
            ExpressionKind::Member { object, name } => self.member(object, *name, span),
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
                self.emit(Op::Index(span));
            }
            ExpressionKind::Lambda {
                parameters, body, ..
            } => {
                let ty = self.type_at(span);
                let result = match self.type_of(ty) {
                    Type::Function { result, .. } => Some(*result),
                    _ => None,
                };
                let file = self.file();
                let parameters = self.parameter_symbols(file, parameters);
                let body = match body {
                    LambdaBody::Expression(value) => Body::Expression(value),
                    LambdaBody::Block(block) => Body::Block(block),
                };
                let unit = self.unit(file, Code::Lambda, None, result, &parameters, body);
                self.set_at(span);
                self.emit(Op::Closure(unit, ty));
            }
            ExpressionKind::List(elements) => {
                let ty = self.type_at(span);
                let element = match self.type_of(ty) {
                    Type::List(element) => Some(*element),
                    _ => None,
                };
                for item in elements {
                    self.expression(item);
                    if self.stores(element) {
                        self.emit(Op::Store(StoreAs::Element(ty)));
                    }
                }
                self.emit(Op::MakeList(elements.len(), ty));
            }
            ExpressionKind::Tuple(elements) => {
                let ty = self.type_at(span);
                let types = match self.type_of(ty) {
                    Type::Tuple(types) => Some(types),
                    _ => None,
                };
                for (position, item) in elements.iter().enumerate() {
                    self.expression(item);
                    let element = types.and_then(|types| types.get(position).copied());
                    if self.stores(element) {
                        self.emit(Op::Store(StoreAs::Item(ty, position)));
                    }
                }
                self.emit(Op::MakeTuple(elements.len(), ty));
            }
            ExpressionKind::New { ty, arguments } => {
                let written = self.written(ty.span);
                for argument in arguments {
                    self.expression(argument);
                }
                let info = NewInfo {
                    ty: written,
                    constructor: self
                        .program
                        .constructor_calls
                        .get(&(self.file(), span))
                        .copied(),
                    arguments: arguments.len(),
                    last_argument: arguments.last().map(|last| self.type_at(last.span)),
                    span,
                };
                self.emit(Op::New(Box::new(info)));
            }
            ExpressionKind::Initializer { ty, fields } => {
                self.emit(Op::Initializer(self.written(ty.span)));
                for field in fields {
                    self.emit(Op::Dup);
                    self.expression(&field.value);
                    let member = self.symbol_at(field.name).expect("a resolved field");
                    self.emit(Op::WriteMember {
                        member,
                        receiver: true,
                    });
                }
            }
            ExpressionKind::AnonymousObject(fields) => {
                let ty = self.type_at(span);
                let Type::Anonymous(types) = self.type_of(ty) else {
                    unreachable!("an anonymous object has an anonymous type")
                };
                for (position, (field, (_, field_type))) in fields.iter().zip(types).enumerate() {
                    self.expression(&field.value);
                    if self.stores(Some(*field_type)) {
                        self.emit(Op::Store(StoreAs::Field(ty, position)));
                    }
                }
                self.emit(Op::MakeAnonymous(fields.len().min(types.len()), ty));
            }
            ExpressionKind::DynamicObject(_) => unreachable!("`new dynamic` is E0017"),
            ExpressionKind::Parenthesized(inner) => self.expression(inner),
            ExpressionKind::Try(inner) => {
                // The code runs with a handler: an exception jumps to
                // `TryError`, which makes the result of the failure.
                let handler = self.emit(Op::PushHandler(0));
                self.builder().scopes.push(Scope::Handler);
                self.expression(inner);
                self.builder().scopes.pop();
                self.emit(Op::PopHandler);
                let ty = self.type_at(span);
                let inner = self.type_at(inner.span);
                self.emit(Op::TryValue { ty, inner });
                let end = self.emit(Op::Jump(0));
                self.patch(handler);
                self.emit(Op::TryError(ty));
                self.patch(end);
                self.join(span);
            }
            ExpressionKind::TypeName(ty) => {
                self.emit(Op::TypeValue(self.written(ty.span)));
            }
            ExpressionKind::Switch { subject, arms } => {
                self.expression(subject);
                let subject = self.temporary(1);
                self.emit(Op::SetLocal(subject));
                let ty = self.type_at(span);
                let mut ends = Vec::new();
                let mut exhaustive = false;
                for arm in arms {
                    let mut misses: Vec<usize> = self
                        .pattern_test(&arm.pattern, subject, span)
                        .into_iter()
                        .collect();
                    if let Some(guard) = &arm.guard {
                        self.expression(guard);
                        misses.push(self.emit(Op::JumpIfFalse(0)));
                    }
                    self.expression(&arm.value);
                    if self.coerces(ty) {
                        self.emit(Op::Coerce(ty));
                    }
                    ends.push(self.emit(Op::Jump(0)));
                    if misses.is_empty() {
                        // `_` matches everything: no arm after it runs.
                        exhaustive = true;
                        break;
                    }
                    for miss in misses {
                        self.patch(miss);
                    }
                }
                if !exhaustive {
                    self.emit(Op::GetLocal(subject));
                    self.emit(Op::NoArm(span));
                }
                for end in ends {
                    self.patch(end);
                }
                self.join(span);
            }
            // `value is pattern`: the test of a `switch` arm, giving a Bool.
            ExpressionKind::Is { value, pattern } => {
                self.expression(value);
                let subject = self.temporary(1);
                self.emit(Op::SetLocal(subject));
                match self.pattern_test(pattern, subject, span) {
                    Some(miss) => {
                        self.emit(Op::Push(Value::Bool(true)));
                        let end = self.emit(Op::Jump(0));
                        self.patch(miss);
                        self.emit(Op::Push(Value::Bool(false)));
                        self.patch(end);
                    }
                    None => {
                        self.emit(Op::Push(Value::Bool(true)));
                    }
                }
                self.join(span);
            }
            ExpressionKind::Error => unreachable!("a program with a syntax error does not run"),
        }
    }

    /// A name: a variable, a constant, a member of `this`, a function or
    /// an enum value, as the checker resolved it.
    fn name(&mut self, span: Span) {
        let symbol = self.symbol_at(span).expect("a resolved name");
        let is_static = self.index.is_static(self.program, symbol);
        let op = match self.kind(symbol) {
            SymbolKind::Variable | SymbolKind::Parameter => return self.read_variable(symbol),
            SymbolKind::Const => match self.index.constants.contains_key(&symbol) {
                true => Op::Constant(symbol),
                // A constant declared in a block is a variable of the block.
                false => return self.read_variable(symbol),
            },
            SymbolKind::Field | SymbolKind::Property | SymbolKind::Method if !is_static => {
                self.emit(Op::This);
                Op::ReadMember(symbol)
            }
            SymbolKind::Field => Op::StaticField(symbol),
            SymbolKind::Property => Op::StaticProperty(symbol),
            SymbolKind::Function | SymbolKind::Method => Op::Push(Value::Function(symbol)),
            SymbolKind::EnumValue => Op::Push(Value::Enum(symbol)),
            _ => unreachable!("a type name is not a value (E0043)"),
        };
        self.emit(op);
    }

    /// The type a name stands for, when `object` names a type or a
    /// namespace and not a value: `Console` in `Console.WriteLine`,
    /// `Shape` in `Shape.Largest`, `Geo` in `Geo.Square`, `T` in `T.Parse`.
    pub(super) fn static_owner(&self, object: &Expression) -> Option<Owner> {
        let symbol = match &object.kind {
            ExpressionKind::Name => {
                let symbol = self.symbol_at(object.span)?;
                if let SymbolKind::TypeParameter = self.kind(symbol) {
                    return Some(Owner::Parameter(symbol));
                }
                symbol
            }
            ExpressionKind::Member { object, name } => {
                // A type parameter never stands for a namespace.
                let Owner::Symbol(qualifier) = self.static_owner(object)? else {
                    return None;
                };
                match self.kind(qualifier) {
                    SymbolKind::Namespace(_) => self.symbol_at(*name)?,
                    _ => return None,
                }
            }
            _ => return None,
        };
        matches!(
            self.kind(symbol),
            SymbolKind::Namespace(_)
                | SymbolKind::Class(_)
                | SymbolKind::Interface(_)
                | SymbolKind::Enum(_)
                | SymbolKind::BuiltinType
        )
        .then_some(Owner::Symbol(symbol))
    }

    fn member_info(&self, name: Span, ty: bazz_check::types::TypeId, called: bool) -> MemberInfo {
        MemberInfo {
            member: self.symbol_at(name),
            name: self.text(name).into(),
            ty,
            called,
        }
    }

    /// `object.name`, not called.
    fn member(&mut self, object: &'a Expression, name: Span, span: Span) {
        let info = self.member_info(name, self.type_at(span), false);
        if let Some(owner) = self.static_owner(object) {
            self.emit(Op::StaticMember(Box::new(info), owner));
            return;
        }
        if matches!(object.kind, ExpressionKind::Base) {
            self.emit(Op::BaseMember(Box::new(info)));
            return;
        }
        self.expression(object);
        // A field not set yet is reported at its name (spec chapter 10).
        self.set_at(name);
        self.emit(Op::Member(Box::new(info)));
    }

    /// Tests the value in slot `subject` against a pattern, and returns
    /// the jump to patch to where the next arm starts when it does not
    /// match; `None` for `_`, which always matches. A constant is compared
    /// with `==`; a type pattern asks `Op::IsType`, and on a match stores
    /// the value in its binding, as a `var` would (a struct is copied).
    fn pattern_test(&mut self, pattern: &'a Pattern, subject: usize, span: Span) -> Option<usize> {
        if let Pattern::Discard(_) = pattern {
            return None;
        }
        self.emit(Op::GetLocal(subject));
        match self.program.pattern_type(self.file(), pattern) {
            Some(tested) => {
                self.emit(Op::IsType(tested));
                let miss = self.emit(Op::JumpIfFalse(0));
                if let Pattern::Type {
                    binding: Some(name),
                    ..
                } = pattern
                {
                    if let Some(symbol) = self.symbol_at(*name) {
                        self.emit(Op::GetLocal(subject));
                        let ty = self.program.symbol_types.get(&symbol).copied();
                        if self.stores(ty) {
                            self.emit(Op::Store(StoreAs::Declared(ty)));
                        }
                        self.define(symbol);
                    }
                }
                Some(miss)
            }
            None => {
                let Pattern::Value(constant) = pattern else {
                    unreachable!("a type pattern always has a type")
                };
                self.expression(constant);
                self.emit(Op::Equals(span));
                Some(self.emit(Op::JumpIfFalse(0)))
            }
        }
    }

    /// `typeof x`: the type of the value while the program runs, or the
    /// type written, `typeof(Point)` (spec chapter 8).
    fn type_of_operand(&mut self, operand: &'a Expression) {
        match &operand.kind {
            ExpressionKind::Parenthesized(inner) => return self.type_of_operand(inner),
            ExpressionKind::TypeName(ty) => {
                self.emit(Op::TypeValue(self.written(ty.span)));
                return;
            }
            ExpressionKind::Name => {
                if let Some(symbol) = self.symbol_at(operand.span) {
                    if let SymbolKind::TypeParameter = self.kind(symbol) {
                        self.emit(Op::BoundType(symbol));
                        return;
                    }
                    if let Some(&ty) = self.index.named_types.get(&symbol) {
                        self.emit(Op::Push(Value::Type(ty)));
                        return;
                    }
                }
            }
            _ => {}
        }
        self.expression(operand);
        self.emit(Op::DynamicType);
    }

    // ----- Calls -----

    /// A call: what it calls, then its arguments, then `Op::Call`. With
    /// `deferred`, the call waits in the frame (`defer`) and leaves nothing
    /// on the stack; otherwise its result is left there.
    pub(super) fn call(&mut self, call: &'a Expression, deferred: bool) {
        let ExpressionKind::Call {
            callee, arguments, ..
        } = &call.kind
        else {
            unreachable!("the parser makes sure this is a call")
        };
        let target = match &callee.kind {
            ExpressionKind::Name => {
                let symbol = self.symbol_at(callee.span).expect("a resolved name");
                match self.kind(symbol) {
                    SymbolKind::Function => CallTarget::Function(symbol),
                    SymbolKind::Method if self.index.is_static(self.program, symbol) => {
                        CallTarget::Function(symbol)
                    }
                    SymbolKind::Method => {
                        self.emit(Op::This);
                        CallTarget::Method(symbol)
                    }
                    _ => {
                        self.expression(callee);
                        CallTarget::Value
                    }
                }
            }
            ExpressionKind::Member { object, name } => {
                match self.member_target(call, object, *name) {
                    Some(target) => target,
                    // `Debug.Assert` in a release build: nothing runs, not
                    // even its arguments.
                    None => {
                        if !deferred {
                            self.emit(Op::Push(Value::Null));
                        }
                        return;
                    }
                }
            }
            ExpressionKind::Base => {
                let class = self
                    .open
                    .last()
                    .and_then(|builder| builder.class)
                    .expect("`base(...)` runs in a constructor");
                let base = self
                    .program
                    .class_info(class)
                    .and_then(|info| info.base)
                    .expect("a class that calls `base(...)` has a base");
                let constructor = self
                    .program
                    .constructor_calls
                    .get(&(self.file(), callee.span))
                    .copied();
                CallTarget::Base {
                    class: base,
                    constructor,
                }
            }
            _ => {
                self.expression(callee);
                CallTarget::Value
            }
        };
        for argument in arguments {
            self.expression(argument);
        }
        let site = match &callee.kind {
            ExpressionKind::Member { name, .. } => *name,
            _ => callee.span,
        };
        let info = CallInfo {
            target,
            arguments: arguments.len(),
            type_arguments: self
                .program
                .type_arguments
                .get(&(self.file(), call.span))
                .cloned(),
            last_argument: arguments.last().map(|last| self.type_at(last.span)),
            site,
            name: self.text(site).into(),
            ty: self.type_at(call.span),
            deferred,
        };
        self.set_at(site);
        self.emit(Op::Call(Box::new(info)));
    }

    /// What `object.name(...)` calls: a static function through its type,
    /// a method of `base`, or a member of the value of `object`. A member
    /// that is not a method is read now, before the arguments, and called
    /// as a value. `None` for a call a release build leaves out.
    fn member_target(
        &mut self,
        call: &'a Expression,
        object: &'a Expression,
        name: Span,
    ) -> Option<CallTarget> {
        let resolved = self.symbol_at(name);
        let program = self.program;
        let callable = |symbol: SymbolId| {
            matches!(
                program.symbol(symbol).kind,
                SymbolKind::Function | SymbolKind::Method
            )
        };
        if let Some(owner) = self.static_owner(object) {
            let debug = self.program.library.get("Debug").copied();
            if let Owner::Symbol(symbol) = owner {
                if Some(symbol) == debug && self.text(name) == "Assert" && self.release {
                    return None;
                }
            }
            let called = |compiler: &mut Self| {
                let info = compiler.member_info(name, compiler.type_at(call.span), true);
                compiler.emit(Op::StaticMember(Box::new(info), owner));
                CallTarget::Value
            };
            return Some(match owner {
                Owner::Symbol(symbol) => {
                    let found =
                        resolved.map(|member| self.index.static_of(self.program, symbol, member));
                    match found {
                        Some(Some(member)) if callable(member) => CallTarget::Function(member),
                        Some(Some(_)) => called(self),
                        Some(None) | None => CallTarget::Native(Some(owner)),
                    }
                }
                // `T.Parse(...)`: which `Parse` runs is known only when the
                // type `T` stands for is.
                Owner::Parameter(_) => match resolved {
                    Some(member) if callable(member) => CallTarget::StaticOf(owner, member),
                    Some(_) => called(self),
                    None => CallTarget::Native(Some(owner)),
                },
            });
        }
        if matches!(object.kind, ExpressionKind::Base) {
            self.emit(Op::This);
            return Some(CallTarget::BaseMethod(
                resolved.expect("`base.M` is resolved"),
            ));
        }
        self.expression(object);
        Some(match resolved {
            Some(symbol) if callable(symbol) => CallTarget::Method(symbol),
            Some(symbol) => {
                self.emit(Op::ReadMember(symbol));
                CallTarget::Value
            }
            None => CallTarget::AnonymousOrNative,
        })
    }
}
