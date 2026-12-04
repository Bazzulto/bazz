//! The instructions of a compiled program as text: what `bazz run
//! --dump-bytecode` prints.
//!
//! Entry point: `listing`. docs/06-vm.md, "Reading bytecode", walks through
//! one listing.
//!
//! Each unit starts with a header: what it is (named as a stack trace
//! names it), its parameters and how many slots it needs, and the cells it
//! captures. Then one line per instruction: its position, the line and
//! column it points at, and the instruction, with symbols and types shown
//! by name.

use std::fmt::Write;

use bazz_check::symbols::{Program, SymbolId};
use bazz_check::types::TypeId;
use bazz_check::ParsedFile;

use super::bytecode::{CallTarget, Capture, Compiled, Op, Owner, Piece, StoreAs, Unit};
use super::exceptions::code_name;
use crate::value::Value;

/// Every unit of `compiled`, in the order the compiler made them.
pub(crate) fn listing(compiled: &Compiled, program: &Program, files: &[ParsedFile]) -> String {
    let mut text = String::new();
    // The library's own units are not the program's: leave them out.
    let shown = compiled
        .units
        .iter()
        .enumerate()
        .filter(|(_, unit)| !files[unit.file].library);
    for (position, (number, unit)) in shown.enumerate() {
        if position > 0 {
            text.push('\n');
        }
        let _ = unit_listing(&mut text, number, unit, program, files);
    }
    text
}

fn unit_listing(
    text: &mut String,
    number: usize,
    unit: &Unit,
    program: &Program,
    files: &[ParsedFile],
) -> std::fmt::Result {
    let names = Names { program };
    let parameters: Vec<String> = unit
        .parameters
        .iter()
        .map(|parameter| {
            let cell = if parameter.boxed { ", in a cell" } else { "" };
            format!(
                "{} in slot {}{cell}",
                names.symbol(parameter.symbol),
                parameter.slot
            )
        })
        .collect();
    writeln!(
        text,
        "unit {number}: {} ({})",
        code_name(program, unit.code),
        files[unit.file].path
    )?;
    if !parameters.is_empty() {
        writeln!(text, "  parameters: {}", parameters.join(", "))?;
    }
    writeln!(text, "  slots: {}", unit.slots)?;
    if !unit.captures.is_empty() {
        let captures: Vec<String> = unit
            .captures
            .iter()
            .map(|capture| match capture {
                Capture::Local(slot) => format!("slot {slot}"),
                Capture::Capture(position) => format!("capture {position}"),
            })
            .collect();
        writeln!(text, "  captures: {}", captures.join(", "))?;
    }
    let source = &files[unit.file].source;
    for (position, (op, span)) in unit.ops.iter().zip(&unit.spans).enumerate() {
        let place = span.start_position(source);
        let at = format!("{}:{}", place.line, place.column);
        writeln!(text, "  {position:>4}  {at:<7} {}", names.op(op))?;
    }
    Ok(())
}

struct Names<'a> {
    program: &'a Program,
}

impl Names<'_> {
    fn symbol(&self, id: SymbolId) -> String {
        let symbol = self.program.symbol(id);
        match symbol
            .parent
            .filter(|&owner| self.program.class_info(owner).is_some())
        {
            Some(owner) => format!("{}.{}", self.program.symbol(owner).name, symbol.name),
            None => symbol.name.clone(),
        }
    }

    fn ty(&self, ty: TypeId) -> String {
        self.program.types.display(ty, self.program)
    }

    fn value(&self, value: &Value) -> String {
        match *value {
            Value::Null => "null".into(),
            Value::Bool(value) => value.to_string(),
            Value::Int(number) => number.to_string(),
            Value::Float(number) => super::display::float_text(number),
            Value::Sized(number, value) => format!("{value} ({})", number.name()),
            Value::Float32(number) => {
                format!("{} (Float32)", super::display::float_text(number.into()))
            }
            Value::Char(character) => format!("'{}'", character.escape_default()),
            Value::Range(start, end) => format!("{start}..{end}"),
            Value::Type(ty) => format!("type {}", self.ty(ty)),
            Value::Enum(id) | Value::Function(id) => self.symbol(id),
            Value::Object(_) | Value::Unset => unreachable!("never an operand"),
        }
    }

    fn owner(&self, owner: Owner) -> String {
        match owner {
            Owner::Symbol(id) => self.symbol(id),
            Owner::Parameter(id) => format!("type parameter {}", self.symbol(id)),
        }
    }

    fn store(&self, store: &StoreAs) -> String {
        match *store {
            StoreAs::Declared(Some(ty)) => format!("as {}", self.ty(ty)),
            StoreAs::Declared(None) => "as declared".into(),
            StoreAs::Element(ty) => format!("as element of {}", self.ty(ty)),
            StoreAs::Item(ty, position) => format!("as item {position} of {}", self.ty(ty)),
            StoreAs::Field(ty, position) => format!("as field {position} of {}", self.ty(ty)),
            StoreAs::ReturnItem(position) => format!("as item {position} of the result"),
        }
    }

    fn op(&self, op: &Op) -> String {
        let member = |member: Option<SymbolId>, name: &str| match member {
            Some(member) => self.symbol(member),
            None => name.to_string(),
        };
        match op {
            Op::Push(value) => format!("Push {}", self.value(value)),
            Op::Integer(value, ty) => format!("Integer {value} as {}", self.ty(*ty)),
            Op::TypeValue(ty) => format!("TypeValue {}", self.ty(*ty)),
            Op::BoundType(id) => format!("BoundType {}", self.symbol(*id)),
            Op::Pop => "Pop".into(),
            Op::Dup => "Dup".into(),
            Op::Swap => "Swap".into(),
            Op::Pick(depth) => format!("Pick {depth}"),
            Op::GetLocal(slot) => format!("GetLocal {slot}"),
            Op::SetLocal(slot) => format!("SetLocal {slot}"),
            Op::NewCell(slot) => format!("NewCell {slot}"),
            Op::GetCell(slot) => format!("GetCell {slot}"),
            Op::SetCell(slot) => format!("SetCell {slot}"),
            Op::GetCapture(position) => format!("GetCapture {position}"),
            Op::SetCapture(position) => format!("SetCapture {position}"),
            Op::GetGlobal(global) => format!("GetGlobal {global}"),
            Op::SetGlobal(global) => format!("SetGlobal {global}"),
            Op::This => "This".into(),
            Op::Store(store) => format!("Store {}", self.store(store)),
            Op::Coerce(ty) => format!("Coerce {}", self.ty(*ty)),
            Op::Constant(id) => format!("Constant {}", self.symbol(*id)),
            Op::StaticField(id) => format!("StaticField {}", self.symbol(*id)),
            Op::StaticProperty(id) => format!("StaticProperty {}", self.symbol(*id)),
            Op::ReadMember(id) => format!("ReadMember {}", self.symbol(*id)),
            Op::Member(info) => format!("Member {}", member(info.member, &info.name)),
            Op::BaseMember(info) => format!("BaseMember {}", member(info.member, &info.name)),
            Op::StaticMember(info, owner) => format!(
                "StaticMember {}.{}{}",
                self.owner(*owner),
                info.name,
                if info.called { ", called" } else { "" }
            ),
            Op::WriteMember { member, receiver } => format!(
                "WriteMember {}{}",
                self.symbol(*member),
                if *receiver { "" } else { ", static" }
            ),
            Op::AnonymousField(name) => format!("AnonymousField {name}"),
            Op::SetAnonymousField(name) => format!("SetAnonymousField {name}"),
            Op::Index(_) => "Index".into(),
            Op::SetIndex(_) => "SetIndex".into(),
            Op::Not => "Not".into(),
            Op::Negate(_) => "Negate".into(),
            Op::Binary(operator, _) => format!("Binary {operator:?}"),
            Op::Equals(_) => "Equals".into(),
            Op::NoArm(_) => "NoArm".into(),
            Op::DynamicType => "DynamicType".into(),
            Op::IsType(ty) => format!("IsType {}", self.ty(*ty)),
            Op::ToText(_) => "ToText".into(),
            Op::Concat(pieces) => {
                let pieces: Vec<String> = pieces
                    .iter()
                    .map(|piece| match piece {
                        Piece::Text(text) => format!("{text:?}"),
                        Piece::Value => "_".into(),
                    })
                    .collect();
                format!("Concat {}", pieces.join(" "))
            }
            Op::MakeList(count, ty) => format!("MakeList {count} as {}", self.ty(*ty)),
            Op::MakeTuple(count, ty) => format!("MakeTuple {count} as {}", self.ty(*ty)),
            Op::MakeAnonymous(count, ty) => format!("MakeAnonymous {count} as {}", self.ty(*ty)),
            Op::MakeReturnTuple(count) => format!("MakeReturnTuple {count}"),
            Op::TupleItem(position) => format!("TupleItem {position}"),
            Op::Closure(unit, ty) => format!("Closure unit {unit} as {}", self.ty(*ty)),
            Op::New(info) => format!("New {} with {} arguments", self.ty(info.ty), info.arguments),
            Op::Initializer(ty) => format!("Initializer {}", self.ty(*ty)),
            Op::Jump(target) => format!("Jump {target}"),
            Op::JumpIfFalse(target) => format!("JumpIfFalse {target}"),
            Op::JumpIfFalseOrPop(target) => format!("JumpIfFalseOrPop {target}"),
            Op::JumpIfTrueOrPop(target) => format!("JumpIfTrueOrPop {target}"),
            Op::IterStart { slot, .. } => format!("IterStart slots {slot}-{}", slot + 1),
            Op::IterNext {
                slot, exit, pair, ..
            } => format!(
                "IterNext slots {slot}-{}, exit {exit}{}",
                slot + 1,
                if *pair { ", pair" } else { "" }
            ),
            Op::Call(info) => {
                let target = match info.target {
                    CallTarget::Function(id) => format!("function {}", self.symbol(id)),
                    CallTarget::Method(id) => format!("method {}", self.symbol(id)),
                    CallTarget::BaseMethod(id) => format!("base method {}", self.symbol(id)),
                    CallTarget::StaticOf(owner, id) => {
                        format!("{} of {}", self.symbol(id), self.owner(owner))
                    }
                    CallTarget::Value => "value".into(),
                    CallTarget::Native(Some(owner)) => {
                        format!("library {}.{}", self.owner(owner), info.name)
                    }
                    CallTarget::Native(None) => format!("library .{}", info.name),
                    CallTarget::AnonymousOrNative => format!(".{}", info.name),
                    CallTarget::Base { class, .. } => format!("base {}", self.symbol(class)),
                };
                let deferred = if info.deferred { ", deferred" } else { "" };
                format!("Call {target} with {} arguments{deferred}", info.arguments)
            }
            Op::Return => "Return".into(),
            Op::PushHandler(target) => format!("PushHandler {target}"),
            Op::PopHandler => "PopHandler".into(),
            Op::Throw(_) => "Throw".into(),
            Op::ThrowCaught => "ThrowCaught".into(),
            Op::CatchTest { ty, otherwise } => {
                format!("CatchTest {}, else {otherwise}", self.ty(*ty))
            }
            Op::Catch => "Catch".into(),
            Op::PopCaught => "PopCaught".into(),
            Op::Rethrow => "Rethrow".into(),
            Op::TryValue { ty, .. } => format!("TryValue as {}", self.ty(*ty)),
            Op::TryError(ty) => format!("TryError as {}", self.ty(*ty)),
        }
    }
}
