//! Expressions: everything that computes a value.
//!
//! Entry point: `Interpreter::eval`. Every expression goes through it, so
//! it is where each value is rooted (see the top of `interpreter.rs`) and
//! where a number literal takes the type the checker gave it: `200` where a
//! Byte is expected is a Byte.
//!
//! The rest of this file is one function per kind of expression that is
//! not a call (`calls.rs`) or an operator on numbers (`numbers.rs`), and
//! the helpers that read Lists, tuples and anonymous objects.

use bazz_check::symbols::SymbolKind;
use bazz_check::types::Type;
use bazz_syntax::ast::{
    BinaryOperator, Expression, ExpressionKind, Pattern, StringPart, UnaryOperator,
};
use bazz_syntax::span::Span;

use super::calls::Lambda;
use super::{Interpreter, Run};
use crate::object::Object;
use crate::value::Value;

impl<'a> Interpreter<'a> {
    /// Computes the value of `expression`, rooted on the shadow stack.
    pub(crate) fn eval(&mut self, expression: &'a Expression) -> Run<Value> {
        self.at = expression.span;
        let value = self.compute(expression)?;
        let value = match value {
            Value::Int(_) | Value::Float(_) => self.coerce(value, self.type_at(expression.span)),
            _ => value,
        };
        Ok(self.root(value))
    }

    fn compute(&mut self, expression: &'a Expression) -> Run<Value> {
        let span = expression.span;
        match &expression.kind {
            ExpressionKind::Integer(value) => Ok(match self.type_of(self.type_at(span)) {
                Type::Sized(number) if number != bazz_check::types::Number::Float32 => {
                    Value::Sized(number, *value)
                }
                _ => Value::Int(*value as i64),
            }),
            ExpressionKind::Float(value) => Ok(Value::Float(*value)),
            ExpressionKind::Char(value) => Ok(Value::Char(*value)),
            ExpressionKind::Bool(value) => Ok(Value::Bool(*value)),
            ExpressionKind::Null => Ok(Value::Null),
            ExpressionKind::String(parts) => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        StringPart::Text { value, .. } => self.push_text(&mut text, value),
                        StringPart::Interpolation(inner) => {
                            let value = self.eval(inner)?;
                            let shown = self.text_of(value, inner.span)?;
                            self.push_text(&mut text, &shown);
                        }
                    }
                }
                Ok(self.new_string(text))
            }
            ExpressionKind::Name => self.name(span),
            ExpressionKind::This => Ok(self.this()),
            ExpressionKind::Base => unreachable!("`base` is always followed by `.` or `(`"),
            ExpressionKind::Unary { operator, operand } => match operator {
                UnaryOperator::Typeof => self.type_of_operand(operand),
                UnaryOperator::Not => match self.eval(operand)? {
                    Value::Bool(value) => Ok(Value::Bool(!value)),
                    _ => unreachable!("`!` applies to a Bool (E0045)"),
                },
                UnaryOperator::Negate => {
                    let value = self.eval(operand)?;
                    match super::numbers::negate(value) {
                        Ok(value) => Ok(value),
                        Err(message) => self.throw_fault(message, span),
                    }
                }
            },
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.binary(*operator, left, right, span),
            ExpressionKind::Call { .. } => match self.prepare_call(expression)? {
                Some(prepared) => self.invoke(prepared),
                None => Ok(Value::Null),
            },
            ExpressionKind::Member { object, name } => self.member(object, *name, span),
            ExpressionKind::Index { object, index } => {
                let object = self.eval(object)?;
                let index = self.eval(index)?;
                self.index_value(object, index, span)
            }
            ExpressionKind::Lambda {
                parameters, body, ..
            } => {
                let ty = self.type_at(span);
                let site = (self.file(), span);
                let lambda = match self.lambda_ids.get(&site) {
                    Some(&lambda) => lambda,
                    None => {
                        let result = match self.type_of(ty) {
                            Type::Function { result, .. } => Some(result),
                            _ => None,
                        };
                        self.lambdas.push(Lambda {
                            file: self.file(),
                            parameters,
                            body,
                            result,
                        });
                        self.lambda_ids.insert(site, self.lambdas.len() - 1);
                        self.lambdas.len() - 1
                    }
                };
                let env = self.frame().env;
                Ok(self.allocate(Object::Closure { lambda, ty, env }))
            }
            ExpressionKind::List(elements) => {
                let ty = self.type_at(span);
                let element = match self.type_of(ty) {
                    Type::List(element) => Some(element),
                    _ => None,
                };
                let mut items = Vec::new();
                for item in elements {
                    let value = self.eval(item)?;
                    items.push(self.store(value, element));
                }
                Ok(self.allocate(Object::List { ty, items }))
            }
            ExpressionKind::Tuple(elements) => {
                let ty = self.type_at(span);
                let types = match self.type_of(ty) {
                    Type::Tuple(types) => types.clone(),
                    _ => Vec::new(),
                };
                let mut items = Vec::new();
                for (position, item) in elements.iter().enumerate() {
                    let value = self.eval(item)?;
                    items.push(self.store(value, types.get(position).copied()));
                }
                Ok(self.allocate(Object::Tuple { ty, items }))
            }
            ExpressionKind::New { ty, arguments } => self.new_object(expression, ty, arguments),
            ExpressionKind::Initializer { ty, fields } => {
                let written = self.written_type(self.file(), ty.span);
                let Type::Class { symbol, .. } = self.type_of(written) else {
                    unreachable!("an initializer makes an object of a class or struct")
                };
                let object = self.construct(symbol, written, None, Vec::new())?;
                for field in fields {
                    let value = self.eval(&field.value)?;
                    let member = self.symbol_at(field.name).expect("a resolved field");
                    self.write_member(Some(object), member, value)?;
                }
                Ok(object)
            }
            ExpressionKind::AnonymousObject(fields) => {
                let ty = self.type_at(span);
                let types: Vec<_> = match self.type_of(ty) {
                    Type::Anonymous(fields) => fields.iter().map(|(_, ty)| *ty).collect(),
                    _ => Vec::new(),
                };
                let mut values = Vec::new();
                for (field, ty) in fields.iter().zip(types) {
                    let value = self.eval(&field.value)?;
                    values.push(self.store(value, Some(ty)));
                }
                Ok(self.allocate(Object::Anonymous { ty, fields: values }))
            }
            ExpressionKind::DynamicObject(_) => unreachable!("`new dynamic` is E0017"),
            ExpressionKind::Parenthesized(inner) => self.eval(inner),
            ExpressionKind::Try(inner) => self.try_expression(inner, span),
            ExpressionKind::TypeName(ty) => {
                Ok(Value::Type(self.written_type(self.file(), ty.span)))
            }
            ExpressionKind::Switch { subject, arms } => {
                let value = self.eval(subject)?;
                let ty = self.type_at(span);
                for arm in arms {
                    let matches = match &arm.pattern {
                        Pattern::Discard(_) => true,
                        Pattern::Value(pattern) => {
                            let pattern = self.eval(pattern)?;
                            self.equals(value, pattern, span)?
                        }
                    };
                    if matches {
                        let result = self.eval(&arm.value)?;
                        return Ok(self.coerce(result, ty));
                    }
                }
                let shown = self.show(value, span)?;
                self.throw_fault(super::faults::no_arm(&shown), span)
            }
            ExpressionKind::Error => unreachable!("a program with a syntax error does not run"),
        }
    }

    /// A name: a variable, a constant, a member of `this`, a function or
    /// an enum value, as the checker resolved it.
    fn name(&mut self, span: Span) -> Run<Value> {
        let symbol = self.symbol_at(span).expect("a resolved name");
        match self.program.symbol(symbol).kind {
            SymbolKind::Variable | SymbolKind::Parameter => Ok(self
                .variable(symbol)
                .expect("the checker makes sure a variable is declared before it is read")),
            SymbolKind::Const => self.constant(symbol),
            SymbolKind::Field | SymbolKind::Property | SymbolKind::Method
                if !self.is_static(symbol) =>
            {
                let this = self.this();
                self.read_member(this, symbol)
            }
            SymbolKind::Field => self.static_field(symbol),
            SymbolKind::Property => self.get_property(None, symbol),
            SymbolKind::Function | SymbolKind::Method => Ok(Value::Function(symbol)),
            SymbolKind::EnumValue => Ok(Value::Enum(symbol)),
            _ => unreachable!("a type name is not a value (E0043)"),
        }
    }

    /// The type a name stands for, when `object` names a type or a
    /// namespace and not a value: `Console` in `Console.WriteLine`,
    /// `Shape` in `Shape.Largest`, `Geo` in `Geo.Square`.
    pub(crate) fn static_owner(
        &self,
        object: &Expression,
    ) -> Option<bazz_check::symbols::SymbolId> {
        let symbol = match &object.kind {
            ExpressionKind::Name => {
                let symbol = self.symbol_at(object.span)?;
                match self.program.symbol(symbol).kind {
                    // `T.Parse`: the type `T` stands for in the running code.
                    SymbolKind::TypeParameter => return Some(self.bound_owner(symbol)),
                    _ => symbol,
                }
            }
            ExpressionKind::Member { object, name } => {
                let qualifier = self.static_owner(object)?;
                match self.program.symbol(qualifier).kind {
                    SymbolKind::Namespace(_) => self.symbol_at(*name)?,
                    _ => return None,
                }
            }
            _ => return None,
        };
        matches!(
            self.program.symbol(symbol).kind,
            SymbolKind::Namespace(_)
                | SymbolKind::Class(_)
                | SymbolKind::Interface(_)
                | SymbolKind::Enum(_)
                | SymbolKind::BuiltinType
        )
        .then_some(symbol)
    }

    /// The class, enum or library type that the type parameter `parameter`
    /// stands for in the running code: the owner of `T.Parse(...)`.
    fn bound_owner(
        &self,
        parameter: bazz_check::symbols::SymbolId,
    ) -> bazz_check::symbols::SymbolId {
        let ty = self
            .bound_type(parameter)
            .expect("a type parameter is bound while its code runs");
        let library = |name: &str| self.program.library[name];
        match self.type_of(ty) {
            Type::Class { symbol, .. } | Type::Enum(symbol) => symbol,
            Type::Int => library("Int"),
            Type::Float => library("Float"),
            Type::Sized(number) => library(number.name()),
            Type::Bool => library("Bool"),
            Type::Char => library("Char"),
            _ => unreachable!("only a type with static methods meets such a constraint"),
        }
    }

    /// `object.name`, not called.
    fn member(&mut self, object: &'a Expression, name: Span, span: Span) -> Run<Value> {
        if let Some(owner) = self.static_owner(object) {
            let member = self
                .symbol_at(name)
                .and_then(|member| self.static_of(owner, member));
            let Some(member) = member else {
                // A static function of the library taken as a value:
                // `Console.WriteLine`.
                let Type::Function { result, .. } = self.type_of(self.type_at(span)) else {
                    unreachable!("a static member of the library is a function")
                };
                return Ok(self.allocate(Object::Native {
                    owner: Some(owner),
                    receiver: None,
                    name: self.text(name).to_string(),
                    result,
                }));
            };
            return match self.program.symbol(member).kind {
                SymbolKind::Property => self.get_property(None, member),
                SymbolKind::Function | SymbolKind::Method => Ok(Value::Function(member)),
                _ => self.read_member(Value::Null, member),
            };
        }
        if matches!(object.kind, ExpressionKind::Base) {
            // `base.Name`: the base class's own member, never an override.
            let this = self.this();
            let Some(member) = self.symbol_at(name) else {
                // `base.Message`: a member of `Error`, from the library.
                return self.library_property(this, self.text(name));
            };
            return match self.program.symbol(member).kind {
                SymbolKind::Property => self.get_property(Some(this), member),
                _ => self.read_member(this, member),
            };
        }
        let receiver = self.eval(object)?;
        // A field not set yet is reported at its name (spec chapter 10).
        self.at = name;
        if let Some(member) = self.symbol_at(name) {
            if matches!(
                self.program.symbol(member).kind,
                SymbolKind::Field | SymbolKind::Property | SymbolKind::Method | SymbolKind::Const
            ) && (self.class_of(receiver).is_some() || self.is_static(member))
            {
                return self.read_member(receiver, member);
            }
            if let Value::Enum(_) = receiver {
                return self.read_member(receiver, member);
            }
        }
        let text = self.text(name);
        if let Some(value) = self.anonymous_field(receiver, text) {
            return Ok(value);
        }
        // A method of the library taken as a value: `xs.Add`.
        if let Type::Function { result, .. } = self.type_of(self.type_at(span)) {
            return Ok(self.allocate(Object::Native {
                owner: None,
                receiver: Some(receiver),
                name: text.to_string(),
                result,
            }));
        }
        self.library_property(receiver, text)
    }

    /// `new C(arguments)`: the object. A constructor that can fail throws
    /// (spec chapter 6).
    fn new_object(
        &mut self,
        expression: &'a Expression,
        written: &'a bazz_syntax::ast::Type,
        arguments: &'a [Expression],
    ) -> Run<Value> {
        let ty = self.written_type(self.file(), written.span);
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.eval(argument)?);
        }
        let Type::Class { symbol, .. } = self.type_of(ty) else {
            // `new Error(message)`, or one of its built-in classes, such as
            // `new IndexError(message)`: the library types with a
            // constructor.
            let class = match self.type_of(ty) {
                Type::BuiltinError(class) => Some(class),
                _ => None,
            };
            let message = self.string(values[0]).to_string();
            return Ok(self.allocate(Object::Error {
                class,
                message,
                inner: Value::Null,
            }));
        };
        let constructor = self
            .program
            .constructor_calls
            .get(&(self.file(), expression.span))
            .copied();
        let values = match self.constructor_params(symbol, constructor) {
            Some((fixed, list)) => self.collect_rest(fixed, list, arguments, values),
            None => values,
        };
        self.at = expression.span;
        self.construct(symbol, ty, constructor, values)
    }

    /// `typeof x`: the type of the value while the program runs, or the
    /// type written, `typeof(Point)` (spec chapter 8).
    fn type_of_operand(&mut self, operand: &'a Expression) -> Run<Value> {
        match &operand.kind {
            ExpressionKind::Parenthesized(inner) => return self.type_of_operand(inner),
            ExpressionKind::TypeName(ty) => {
                return Ok(Value::Type(self.written_type(self.file(), ty.span)))
            }
            ExpressionKind::Name => {
                if let Some(symbol) = self.symbol_at(operand.span) {
                    if let SymbolKind::TypeParameter = self.program.symbol(symbol).kind {
                        // `typeof(T)`: the type argument of the running generic
                        // code, or `T` itself where nothing binds it.
                        let named = self.index.named_types[&symbol];
                        return Ok(Value::Type(self.bound_type(symbol).unwrap_or(named)));
                    }
                    if let Some(&ty) = self.index.named_types.get(&symbol) {
                        return Ok(Value::Type(ty));
                    }
                }
            }
            _ => {}
        }
        let value = self.eval(operand)?;
        Ok(Value::Type(self.dynamic_type(value)))
    }

    // ----- Lists, tuples and anonymous objects -----

    pub(crate) fn list_items(&self, list: Value) -> Vec<Value> {
        match self.heap.get(list.handle().expect("a List")) {
            Object::List { items, .. } => items.clone(),
            _ => unreachable!("a List"),
        }
    }

    pub(crate) fn tuple_items(&self, tuple: Value) -> Vec<Value> {
        match self.heap.get(tuple.handle().expect("a tuple")) {
            Object::Tuple { items, .. } => items.clone(),
            _ => unreachable!("a tuple"),
        }
    }

    /// The field `name` of an anonymous object; `None` for any other value.
    pub(crate) fn anonymous_field(&self, receiver: Value, name: &str) -> Option<Value> {
        let Object::Anonymous { ty, fields } = self.heap.get(receiver.handle()?) else {
            return None;
        };
        let Type::Anonymous(types) = self.type_of(*ty) else {
            return None;
        };
        let position = types.iter().position(|(field, _)| field == name)?;
        Some(fields[position])
    }

    pub(crate) fn set_anonymous_field(&mut self, receiver: Value, name: &str, value: Value) {
        let handle = receiver.handle().expect("an anonymous object");
        let Object::Anonymous { ty, .. } = self.heap.get(handle) else {
            unreachable!("an anonymous object")
        };
        let Type::Anonymous(types) = self.type_of(*ty) else {
            unreachable!("an anonymous type")
        };
        let position = types
            .iter()
            .position(|(field, _)| field == name)
            .expect("a field of the type (E0016)");
        let value = self.store(value, Some(types[position].1));
        if let Object::Anonymous { fields, .. } = self.heap.get_mut(handle) {
            fields[position] = value;
        }
    }

    /// `object[index]`: an element of a List, a Char of a String, or an
    /// object's indexer.
    pub(crate) fn index_value(&mut self, object: Value, index: Value, span: Span) -> Run<Value> {
        if self.class_of(object).is_some() {
            self.at = span;
            return self.get_indexer(object, index);
        }
        let Value::Int(position) = index else {
            unreachable!("a List or a String is indexed by an Int (E0043)")
        };
        match self.heap.get(object.handle().expect("a List or a String")) {
            Object::List { items, .. } => match usize::try_from(position)
                .ok()
                .and_then(|position| items.get(position))
            {
                Some(&item) => Ok(item),
                None => {
                    let length = items.len();
                    self.throw_fault(super::faults::list_index(position, length), span)
                }
            },
            Object::String(text) => match usize::try_from(position)
                .ok()
                .and_then(|position| text.chars().nth(position))
            {
                Some(character) => Ok(Value::Char(character)),
                None => {
                    let length = text.chars().count();
                    self.throw_fault(super::faults::string_index(position, length), span)
                }
            },
            _ => unreachable!("only Lists, Strings and objects with an indexer are indexed"),
        }
    }

    pub(crate) fn set_index(
        &mut self,
        object: Value,
        index: Value,
        value: Value,
        span: Span,
    ) -> Run<()> {
        if self.class_of(object).is_some() {
            self.at = span;
            return self.set_indexer(object, index, value);
        }
        let Value::Int(position) = index else {
            unreachable!("a List is indexed by an Int (E0043)")
        };
        let handle = object.handle().expect("a List");
        let (ty, length) = match self.heap.get(handle) {
            Object::List { ty, items } => (*ty, items.len()),
            _ => unreachable!("only a List element can be assigned (E0049)"),
        };
        let element = match self.type_of(ty) {
            Type::List(element) => Some(element),
            _ => None,
        };
        let value = self.store(value, element);
        match usize::try_from(position).ok().filter(|&p| p < length) {
            Some(position) => {
                if let Object::List { items, .. } = self.heap.get_mut(handle) {
                    items[position] = value;
                }
                Ok(())
            }
            None => self.throw_fault(super::faults::list_index(position, length), span),
        }
    }

    /// Calls `each` with every element of an `IEnumerable`: a List, a
    /// String, a Range, or an object of a class that implements it (spec
    /// chapter 5, "Iteration"). `each` returns false to stop.
    pub(crate) fn iterate(
        &mut self,
        iterable: Value,
        span: Span,
        mut each: impl FnMut(&mut Self, Value) -> Run<bool>,
    ) -> Run<()> {
        if let Value::Range(start, end) = iterable {
            for number in start..end {
                let height = self.stack.len();
                let go_on = each(self, Value::Int(number))?;
                self.stack.truncate(height);
                if !go_on {
                    break;
                }
            }
            return Ok(());
        }
        if let Some(class) = self.class_of(iterable) {
            let get = self
                .find_member(class, "GetEnumerator")
                .expect("an IEnumerable");
            let get = self.dispatch(iterable, get);
            self.at = span;
            let walker = self.call_function(get, Some(iterable), Vec::new(), Vec::new())?;
            let walker_class = self.class_of(walker).expect("an IEnumerator object");
            let next = self
                .find_member(walker_class, "MoveNext")
                .expect("MoveNext");
            let next = self.dispatch(walker, next);
            let current = self.find_member(walker_class, "Current").expect("Current");
            loop {
                let height = self.stack.len();
                self.at = span;
                let Value::Bool(more) =
                    self.call_function(next, Some(walker), Vec::new(), Vec::new())?
                else {
                    unreachable!("MoveNext gives a Bool")
                };
                if !more {
                    break;
                }
                self.at = span;
                let item = self.read_member(walker, current)?;
                let go_on = each(self, item)?;
                self.stack.truncate(height);
                if !go_on {
                    break;
                }
            }
            return Ok(());
        }
        let handle = iterable.handle().expect("a List or a String");
        let mut position = 0;
        loop {
            let item = match self.heap.get(handle) {
                Object::List { items, .. } => items.get(position).copied(),
                Object::String(text) => text.chars().nth(position).map(Value::Char),
                _ => unreachable!("`for` goes over an IEnumerable (E0043), at {span:?}"),
            };
            let Some(item) = item else {
                break;
            };
            position += 1;
            let height = self.stack.len();
            let go_on = each(self, item)?;
            self.stack.truncate(height);
            if !go_on {
                break;
            }
        }
        Ok(())
    }

    /// A value about to be stored in a variable, a field, a parameter or a
    /// List of type `ty`: an Int becomes a Float where a Float is expected
    /// (the one implicit conversion, spec chapter 3), and a struct is
    /// copied, because a struct is a value (spec chapter 6, "Structs").
    pub(crate) fn store(&mut self, value: Value, ty: Option<bazz_check::types::TypeId>) -> Value {
        let value = match ty {
            Some(ty) => self.coerce(value, ty),
            None => value,
        };
        self.copy_struct(value)
    }

    fn copy_struct(&mut self, value: Value) -> Value {
        let Some(class) = self.class_of(value) else {
            return value;
        };
        if !self.program.is_struct(class) {
            return value;
        }
        let Object::Instance { ty, fields, .. } = self.heap.get(value.handle().expect("a struct"))
        else {
            unreachable!("a struct is an instance")
        };
        let (ty, fields) = (*ty, fields.clone());
        let mut copied = Vec::new();
        for field in fields {
            // A struct inside a struct is part of its value: copy it too.
            copied.push(self.copy_struct(field));
        }
        self.allocate(Object::Instance {
            class,
            ty,
            fields: copied,
        })
    }

    /// `left operator right`, with `&&` and `||` stopping early.
    fn binary(
        &mut self,
        operator: BinaryOperator,
        left: &'a Expression,
        right: &'a Expression,
        span: Span,
    ) -> Run<Value> {
        let left = self.eval(left)?;
        match (operator, left) {
            (BinaryOperator::And, Value::Bool(false)) => return Ok(Value::Bool(false)),
            (BinaryOperator::Or, Value::Bool(true)) => return Ok(Value::Bool(true)),
            _ => {}
        }
        let right = self.eval(right)?;
        self.binary_values(operator, left, right, span)
    }
}
