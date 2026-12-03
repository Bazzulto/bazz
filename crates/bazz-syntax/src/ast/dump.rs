//! A compact text form of the syntax tree, for tests and debugging.
//!
//! Entry point: `file`. `a + b * c` prints as `(+ a (* b c))`.
//!
//! A tree printed with `{:?}` is dozens of lines of nested structs, and the
//! one detail a test cares about drowns in it. This form is an
//! S-expression, the notation of Lisp: every node is `(what its-parts...)`,
//! so the shape of the tree is the shape of the parentheses. Types print as
//! you write them in Bazz (`List<Int>`, `String?`), and a name prints as its
//! text. The output is meant for people, not for parsing back.

use super::*;

/// The whole file: the namespace line, if any, then one line per item.
pub fn file(file: &File, source: &str) -> String {
    let mut lines = Vec::new();
    if let Some(namespace) = &file.namespace {
        lines.push(format!("(namespace {})", path(namespace, source)));
    }
    for item in &file.items {
        lines.push(match item {
            Item::Function(function) => self::function(function, source),
            Item::Class(class) => self::class(class, source),
            Item::Interface(interface) => self::interface(interface, source),
            Item::Enum(declaration) => self::enumeration(declaration, source),
            Item::Statement(statement) => self::statement(statement, source),
        });
    }
    lines.join("\n")
}

/// `(head part part ...)`, skipping the parts that are empty.
fn list(head: &str, parts: Vec<String>) -> String {
    let mut text = format!("({head}");
    for part in parts.into_iter().filter(|part| !part.is_empty()) {
        text.push(' ');
        text.push_str(&part);
    }
    text.push(')');
    text
}

fn path(path: &Path, source: &str) -> String {
    let names: Vec<&str> = path
        .segments
        .iter()
        .map(|segment| segment.text(source))
        .collect();
    names.join(".")
}

fn visibility(visibility: &Option<Visibility>) -> String {
    match visibility.map(|visibility| visibility.kind) {
        None => String::new(),
        Some(VisibilityKind::Private) => "private".to_string(),
        Some(VisibilityKind::Protected) => "protected".to_string(),
        Some(VisibilityKind::Internal) => "internal".to_string(),
        Some(VisibilityKind::Public) => "public".to_string(),
    }
}

fn flag(set: bool, word: &str) -> String {
    if set {
        word.to_string()
    } else {
        String::new()
    }
}

/// `Name` or `Name<T, U>`.
fn generic_name(name: Span, parameters: &[Span], source: &str) -> String {
    if parameters.is_empty() {
        return name.text(source).to_string();
    }
    let parameters: Vec<&str> = parameters.iter().map(|span| span.text(source)).collect();
    format!("{}<{}>", name.text(source), parameters.join(", "))
}

/// `(a:Int b:Int)`, or `(x)` for a lambda parameter without a type.
fn parameters(parameters: &[Parameter], source: &str) -> String {
    let parameters: Vec<String> = parameters
        .iter()
        .map(|parameter| {
            let params = if parameter.params.is_some() {
                "params "
            } else {
                ""
            };
            match &parameter.ty {
                Some(ty) => format!(
                    "{params}{}:{}",
                    parameter.name.text(source),
                    self::ty(ty, source)
                ),
                None => parameter.name.text(source).to_string(),
            }
        })
        .collect();
    format!("({})", parameters.join(" "))
}

fn function(function: &Function, source: &str) -> String {
    let mut parts = vec![
        visibility(&function.visibility),
        flag(function.is_static, "static"),
        flag(function.is_abstract, "abstract"),
        flag(function.is_override, "override"),
        generic_name(function.name, &function.type_parameters, source),
        parameters(&function.parameters, source),
    ];
    if let Some(result) = &function.result {
        parts.push(ty(result, source));
    }
    parts.push(flag(function.throws.is_some(), "throws"));
    parts.extend(constraints(&function.constraints, source));
    if let Some(body) = &function.body {
        parts.push(block(body, source));
    }
    list("function", parts)
}

/// `(where T IComparable<T>)`, one per `where`.
fn constraints(constraints: &[Constraint], source: &str) -> Vec<String> {
    constraints
        .iter()
        .map(|constraint| {
            let mut parts = vec![constraint.parameter.text(source).to_string()];
            parts.extend(
                constraint
                    .interfaces
                    .iter()
                    .map(|interface| ty(interface, source)),
            );
            list("where", parts)
        })
        .collect()
}

/// `(: Base IDescribable)`, or nothing when there are no bases.
fn bases(bases: &[Type], source: &str) -> String {
    if bases.is_empty() {
        return String::new();
    }
    list(":", bases.iter().map(|base| ty(base, source)).collect())
}

fn class(class: &Class, source: &str) -> String {
    let mut parts = vec![
        visibility(&class.visibility),
        flag(class.is_abstract, "abstract"),
        generic_name(class.name, &class.type_parameters, source),
    ];
    parts.push(bases(&class.bases, source));
    parts.extend(constraints(&class.constraints, source));
    for member in &class.members {
        parts.push(match member {
            Member::Field(field) => list(
                "field",
                vec![
                    visibility(&field.visibility),
                    flag(field.is_static, "static"),
                    flag(field.is_readonly, "readonly"),
                    format!("{}:{}", field.name.text(source), ty(&field.ty, source)),
                    field
                        .value
                        .as_ref()
                        .map_or(String::new(), |value| expression(value, source)),
                ],
            ),
            Member::Method(method) => function(method, source),
            Member::Constructor(constructor) => list(
                "new",
                vec![
                    visibility(&constructor.visibility),
                    parameters(&constructor.parameters, source),
                    flag(constructor.throws.is_some(), "throws"),
                    block(&constructor.body, source),
                ],
            ),
            Member::Const(constant) => self::constant(constant, source),
            Member::Property(property) => self::property(property, source),
            Member::Indexer(indexer) => list(
                "this",
                vec![
                    visibility(&indexer.visibility),
                    parameters(std::slice::from_ref(&indexer.parameter), source),
                    ty(&indexer.ty, source),
                    property_body(&indexer.body, source),
                ],
            ),
        });
    }
    list(if class.is_struct { "struct" } else { "class" }, parts)
}

/// `(property public static Name:String (get) (private set))`.
fn property(property: &Property, source: &str) -> String {
    list(
        "property",
        vec![
            visibility(&property.visibility),
            flag(property.is_static, "static"),
            format!(
                "{}:{}",
                property.name.text(source),
                ty(&property.ty, source)
            ),
            property_body(&property.body, source),
        ],
    )
}

/// `(get) (private set (block ...))`, or `(=> expression)`.
fn property_body(body: &PropertyBody, source: &str) -> String {
    match body {
        PropertyBody::Expression(value) => list("=>", vec![expression(value, source)]),
        PropertyBody::Accessors { get, set } => {
            let accessors: Vec<String> = get
                .iter()
                .chain(set)
                .map(|accessor| {
                    list(
                        accessor.keyword.text(source),
                        vec![
                            visibility(&accessor.visibility),
                            accessor
                                .body
                                .as_ref()
                                .map_or(String::new(), |body| block(body, source)),
                        ],
                    )
                })
                .collect();
            accessors.join(" ")
        }
    }
}

/// `(enum Color (Red) (Open 1) (function ...))`.
fn enumeration(declaration: &Enum, source: &str) -> String {
    let mut parts = vec![
        visibility(&declaration.visibility),
        declaration.name.text(source).to_string(),
    ];
    for value in &declaration.values {
        parts.push(list(
            value.name.text(source),
            vec![value
                .value
                .as_ref()
                .map_or(String::new(), |value| expression(value, source))],
        ));
    }
    parts.extend(
        declaration
            .methods
            .iter()
            .map(|method| function(method, source)),
    );
    list(
        if declaration.is_open {
            "open-enum"
        } else {
            "enum"
        },
        parts,
    )
}

fn interface(interface: &Interface, source: &str) -> String {
    let mut parts = vec![
        visibility(&interface.visibility),
        generic_name(interface.name, &interface.type_parameters, source),
        bases(&interface.bases, source),
    ];
    parts.extend(constraints(&interface.constraints, source));
    parts.extend(
        interface
            .methods
            .iter()
            .map(|method| function(method, source)),
    );
    parts.extend(
        interface
            .properties
            .iter()
            .map(|property| self::property(property, source)),
    );
    list("interface", parts)
}

fn constant(constant: &Const, source: &str) -> String {
    list(
        "const",
        vec![
            visibility(&constant.visibility),
            match &constant.ty {
                Some(ty) => format!("{}:{}", constant.name.text(source), self::ty(ty, source)),
                None => constant.name.text(source).to_string(),
            },
            expression(&constant.value, source),
        ],
    )
}

fn block(block: &Block, source: &str) -> String {
    list(
        "block",
        block
            .statements
            .iter()
            .map(|statement| self::statement(statement, source))
            .collect(),
    )
}

fn statement(statement: &Statement, source: &str) -> String {
    match &statement.kind {
        StatementKind::Var { names, ty, value } => {
            let names: Vec<&str> = names.iter().map(|name| name.text(source)).collect();
            let mut target = if names.len() == 1 {
                names[0].to_string()
            } else {
                format!("({})", names.join(" "))
            };
            if let Some(ty) = ty {
                target = format!("{target}:{}", self::ty(ty, source));
            }
            let value = value
                .as_ref()
                .map_or(String::new(), |value| expression(value, source));
            list("var", vec![target, value])
        }
        StatementKind::Const(constant) => self::constant(constant, source),
        StatementKind::Assign {
            target,
            operator,
            value,
        } => {
            let operator = match operator {
                AssignOperator::Assign => "=",
                AssignOperator::Add => "+=",
                AssignOperator::Subtract => "-=",
                AssignOperator::Multiply => "*=",
                AssignOperator::Divide => "/=",
            };
            list(
                operator,
                vec![expression(target, source), expression(value, source)],
            )
        }
        StatementKind::Expression(value) => expression(value, source),
        StatementKind::If {
            condition,
            then_block,
            else_branch,
        } => list(
            "if",
            vec![
                expression(condition, source),
                block(then_block, source),
                else_branch
                    .as_ref()
                    .map_or(String::new(), |branch| self::statement(branch, source)),
            ],
        ),
        StatementKind::While { condition, body } => list(
            "while",
            vec![expression(condition, source), block(body, source)],
        ),
        StatementKind::For {
            index,
            variable,
            iterable,
            body,
        } => list(
            "for",
            vec![
                match index {
                    Some(index) => format!("({} {})", index.text(source), variable.text(source)),
                    None => variable.text(source).to_string(),
                },
                expression(iterable, source),
                block(body, source),
            ],
        ),
        StatementKind::Return(values) => list("return", expressions(values, source)),
        StatementKind::Break => "(break)".to_string(),
        StatementKind::Continue => "(continue)".to_string(),
        StatementKind::Defer(call) => list("defer", vec![expression(call, source)]),
        StatementKind::Throw(value) => list(
            "throw",
            vec![value
                .as_ref()
                .map_or(String::new(), |value| expression(value, source))],
        ),
        StatementKind::Try {
            body,
            catches,
            finally,
        } => {
            let mut parts = vec![block(body, source)];
            parts.extend(catches.iter().map(|catch| {
                list(
                    "catch",
                    vec![
                        format!("{}:{}", catch.name.text(source), ty(&catch.ty, source)),
                        block(&catch.body, source),
                    ],
                )
            }));
            if let Some(finally) = finally {
                parts.push(list("finally", vec![block(finally, source)]));
            }
            list("try", parts)
        }
        StatementKind::Block(inner) => block(inner, source),
        StatementKind::Import(import) => {
            let mut parts = vec![path(&import.path, source)];
            match &import.kind {
                ImportKind::Whole => {}
                ImportKind::Alias(alias) => {
                    parts.push("as".to_string());
                    parts.push(alias.text(source).to_string());
                }
                ImportKind::Selective(names) => {
                    let names: Vec<&str> = names.iter().map(|name| name.text(source)).collect();
                    parts.push(format!("{{{}}}", names.join(" ")));
                }
            }
            list("import", parts)
        }
    }
}

fn expressions(values: &[Expression], source: &str) -> Vec<String> {
    values
        .iter()
        .map(|value| expression(value, source))
        .collect()
}

/// One expression, such as `(+ a (* b c))`.
pub fn expression(value: &Expression, source: &str) -> String {
    match &value.kind {
        ExpressionKind::Integer(number) => number.to_string(),
        ExpressionKind::Float(number) => format!("{number:?}"),
        ExpressionKind::Char(character) => format!("{character:?}"),
        ExpressionKind::Bool(truth) => truth.to_string(),
        ExpressionKind::Null => "null".to_string(),
        ExpressionKind::String(parts) => list(
            "string",
            parts
                .iter()
                .map(|part| match part {
                    StringPart::Text { value, .. } => format!("{value:?}"),
                    StringPart::Interpolation(inner) => expression(inner, source),
                })
                .collect(),
        ),
        ExpressionKind::Name => value.span.text(source).to_string(),
        ExpressionKind::This => "this".to_string(),
        ExpressionKind::Base => "base".to_string(),
        ExpressionKind::Unary { operator, operand } => {
            let operator = match operator {
                UnaryOperator::Negate => "-",
                UnaryOperator::Not => "!",
                UnaryOperator::Typeof => "typeof",
            };
            list(operator, vec![expression(operand, source)])
        }
        ExpressionKind::Binary {
            operator,
            left,
            right,
        } => list(
            operator.as_str(),
            vec![expression(left, source), expression(right, source)],
        ),
        ExpressionKind::Call {
            callee,
            type_arguments,
            arguments,
        } => {
            let mut callee = expression(callee, source);
            if !type_arguments.is_empty() {
                let types: Vec<String> = type_arguments.iter().map(|t| ty(t, source)).collect();
                callee = format!("{callee}<{}>", types.join(", "));
            }
            let mut parts = vec![callee];
            parts.extend(expressions(arguments, source));
            list("call", parts)
        }
        ExpressionKind::Member { object, name } => list(
            ".",
            vec![expression(object, source), name.text(source).to_string()],
        ),
        ExpressionKind::Index { object, index } => list(
            "index",
            vec![expression(object, source), expression(index, source)],
        ),
        ExpressionKind::Lambda {
            parameters,
            result,
            throws,
            body,
        } => {
            let body = match body {
                LambdaBody::Expression(inner) => expression(inner, source),
                LambdaBody::Block(inner) => block(inner, source),
            };
            let result = result
                .as_ref()
                .map_or(String::new(), |result| ty(result, source));
            list(
                "lambda",
                vec![
                    self::parameters(parameters, source),
                    result,
                    flag(throws.is_some(), "throws"),
                    body,
                ],
            )
        }
        ExpressionKind::List(elements) => list("list", expressions(elements, source)),
        ExpressionKind::Tuple(elements) => list("tuple", expressions(elements, source)),
        ExpressionKind::New { ty, arguments } => {
            let mut parts = vec![self::ty(ty, source)];
            parts.extend(expressions(arguments, source));
            list("new", parts)
        }
        ExpressionKind::Initializer { ty, fields } => {
            let mut parts = vec![self::ty(ty, source)];
            parts.extend(object_fields(fields, source));
            list("init", parts)
        }
        ExpressionKind::Switch { subject, arms } => {
            let mut parts = vec![expression(subject, source)];
            parts.extend(arms.iter().map(|arm| {
                let mut arm_parts = vec![pattern(&arm.pattern, source)];
                if let Some(guard) = &arm.guard {
                    arm_parts.push(list("when", vec![expression(guard, source)]));
                }
                arm_parts.push(expression(&arm.value, source));
                list("=>", arm_parts)
            }));
            list("switch", parts)
        }
        ExpressionKind::Is {
            value,
            pattern: tested,
        } => list(
            "is",
            vec![expression(value, source), pattern(tested, source)],
        ),
        ExpressionKind::AnonymousObject(fields) => list("object", object_fields(fields, source)),
        ExpressionKind::DynamicObject(fields) => list("dynamic", object_fields(fields, source)),
        ExpressionKind::Parenthesized(inner) => list("paren", vec![expression(inner, source)]),
        ExpressionKind::TypeName(written) => list("type", vec![ty(written, source)]),
        ExpressionKind::Try(inner) => list("try", vec![expression(inner, source)]),
        ExpressionKind::Error => "<error>".to_string(),
    }
}

fn object_fields(fields: &[ObjectField], source: &str) -> Vec<String> {
    fields
        .iter()
        .map(|field| {
            format!(
                "({} {})",
                field.name.text(source),
                expression(&field.value, source)
            )
        })
        .collect()
}

/// A pattern: `_`, a value such as `(. Color Red)`, or a type with its
/// binding, `(Circle c)`.
fn pattern(pattern: &Pattern, source: &str) -> String {
    match pattern {
        Pattern::Discard(_) => "_".to_string(),
        Pattern::Value(value) => expression(value, source),
        Pattern::Type { ty, binding: None } => self::ty(ty, source),
        Pattern::Type {
            ty,
            binding: Some(name),
        } => list(&self::ty(ty, source), vec![name.text(source).to_string()]),
    }
}

/// A type, written as in Bazz: `List<Int>`, `(Int, Error)`, `(Int) => Int`.
fn ty(ty: &Type, source: &str) -> String {
    let join = |types: &[Type]| -> String {
        let types: Vec<String> = types.iter().map(|inner| self::ty(inner, source)).collect();
        types.join(", ")
    };
    match &ty.kind {
        TypeKind::Named { path, arguments } if arguments.is_empty() => self::path(path, source),
        TypeKind::Named { path, arguments } => {
            format!("{}<{}>", self::path(path, source), join(arguments))
        }
        // `((Int) => Int)?`: without the parentheses it would read as a
        // function that returns an `Int?`.
        TypeKind::Nullable(inner) if matches!(inner.kind, TypeKind::Function { .. }) => {
            format!("({})?", self::ty(inner, source))
        }
        TypeKind::Nullable(inner) => format!("{}?", self::ty(inner, source)),
        TypeKind::Tuple(elements) => format!("({})", join(elements)),
        TypeKind::Function {
            parameters,
            result,
            throws,
        } => {
            let throws = if *throws { " throws" } else { "" };
            format!(
                "({}){throws} => {}",
                join(parameters),
                self::ty(result, source)
            )
        }
        TypeKind::Error => "<error>".to_string(),
    }
}
