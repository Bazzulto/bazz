//! How each piece of a compiled program is written as bytes, and read back.
//!
//! Entry points: `Writer`, `Reader` and the trait `Codec`, which every type
//! that goes into a bytecode file implements. `bytecode_file.rs` lays the
//! pieces out in sections; this file only knows how one value looks.
//!
//! # The encoding
//!
//! Everything is little-endian and has a fixed width, so a reader never
//! has to guess:
//!
//! - integers: `u8`, `u32` for ids, `u64` for sizes and positions, `i64`,
//!   `i128`; a `Float` is the 8 bytes of its IEEE 754 bits, so it comes
//!   back exactly;
//! - a `Bool` is one byte, 0 or 1; a `Char` is its code point as a `u32`;
//! - text is its length in bytes, a `u64`, then its UTF-8 bytes;
//! - a list is its length, then each element; an optional value is a byte,
//!   0 for none, 1 then the value;
//! - a table (`HashMap`) is a list of its entries *sorted by key*: a
//!   `HashMap` iterates in a different order in every process, and sorting
//!   is what makes the same program give the same bytes every time;
//! - an enum is a tag byte, then the fields of that variant, in order.
//!
//! Why not a crate such as serde? Bazz has no dependencies, on purpose: the
//! whole compiler is here to read. The two macros below write both
//! directions of a type from one list of its fields, so writing and reading
//! cannot disagree on the order.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use bazz_check::symbols::{
    ClassInfo, Namespace, NamespaceId, Symbol, SymbolId, SymbolKind, Visibility,
};
use bazz_check::types::{BuiltinError, Number, Signature, Type, TypeId, TypeTable};
use bazz_syntax::ast::BinaryOperator;
use bazz_syntax::span::Span;

use super::super::bytecode::{
    CallInfo, CallTarget, Capture, Compiled, DebugInfo, LocalVariable, MemberInfo, NewInfo, Op,
    Owner, Parameter, Piece, StatementStart, StoreAs, Unit,
};
use super::super::classes::{ClassData, ConstructorData, FunctionData, Index};
use super::super::{Code, Common};
use crate::heap::Handle;
use crate::value::Value;

/// The bytes of a file being written.
#[derive(Default)]
pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
    /// A release build: every `Span` is written as 0..0, so the file holds
    /// no position of the source (`compile_to_bytecode`).
    pub(crate) strip_positions: bool,
}

impl Writer {
    pub(crate) fn u8(&mut self, byte: u8) {
        self.bytes.push(byte);
    }

    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }
}

/// The bytes of a file being read, and how far the reading got. Every read
/// checks that the bytes are there: a damaged file gives an error, never a
/// crash.
pub(crate) struct Reader<'b> {
    bytes: &'b [u8],
    at: usize,
}

impl<'b> Reader<'b> {
    pub(crate) fn new(bytes: &'b [u8]) -> Reader<'b> {
        Reader { bytes, at: 0 }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub(crate) fn raw(&mut self, count: usize) -> Result<&'b [u8], String> {
        if count > self.remaining() {
            return Err("it ends too early".into());
        }
        let bytes = &self.bytes[self.at..self.at + count];
        self.at += count;
        Ok(bytes)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, String> {
        Ok(self.raw(1)?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.raw(N)?.try_into().expect("N bytes"))
    }

    /// A length or a count: at most the bytes left, since every element
    /// takes at least one byte. A damaged count cannot make the reader ask
    /// for more memory than the file has.
    fn count(&mut self) -> Result<usize, String> {
        let count = usize::decode(self)?;
        match count <= self.remaining() {
            true => Ok(count),
            false => Err(format!(
                "it holds a count of {count}, too big for what is left"
            )),
        }
    }
}

/// A type that a bytecode file can hold.
pub(crate) trait Codec: Sized {
    fn encode(&self, writer: &mut Writer);
    fn decode(reader: &mut Reader) -> Result<Self, String>;
}

// ----- Numbers, text and containers -----

macro_rules! codec_number {
    ($($ty:ty),*) => {$(
        impl Codec for $ty {
            fn encode(&self, writer: &mut Writer) {
                writer.raw(&self.to_le_bytes());
            }
            fn decode(reader: &mut Reader) -> Result<Self, String> {
                Ok(<$ty>::from_le_bytes(reader.array()?))
            }
        }
    )*};
}

codec_number!(u32, u64, i64, i128, f32, f64);

impl Codec for usize {
    fn encode(&self, writer: &mut Writer) {
        (*self as u64).encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        usize::try_from(u64::decode(reader)?).map_err(|_| "it holds a number too big".into())
    }
}

impl Codec for bool {
    fn encode(&self, writer: &mut Writer) {
        writer.u8(*self as u8);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        match reader.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            byte => Err(format!("it holds {byte} where a Bool should be")),
        }
    }
}

impl Codec for char {
    fn encode(&self, writer: &mut Writer) {
        (*self as u32).encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        let code = u32::decode(reader)?;
        char::from_u32(code).ok_or_else(|| format!("it holds {code}, which is no character"))
    }
}

impl Codec for String {
    fn encode(&self, writer: &mut Writer) {
        self.len().encode(writer);
        writer.raw(self.as_bytes());
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        let length = reader.count()?;
        let bytes = reader.raw(length)?.to_vec();
        String::from_utf8(bytes).map_err(|_| "it holds text that is not UTF-8".into())
    }
}

impl Codec for Box<str> {
    fn encode(&self, writer: &mut Writer) {
        self.to_string().encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok(String::decode(reader)?.into())
    }
}

impl<T: Codec> Codec for Box<T> {
    fn encode(&self, writer: &mut Writer) {
        (**self).encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok(Box::new(T::decode(reader)?))
    }
}

impl<T: Codec> Codec for Vec<T> {
    fn encode(&self, writer: &mut Writer) {
        self.len().encode(writer);
        for item in self {
            item.encode(writer);
        }
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        let count = reader.count()?;
        (0..count).map(|_| T::decode(reader)).collect()
    }
}

impl<T: Codec> Codec for Box<[T]> {
    fn encode(&self, writer: &mut Writer) {
        self.len().encode(writer);
        for item in self.iter() {
            item.encode(writer);
        }
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok(Vec::<T>::decode(reader)?.into_boxed_slice())
    }
}

impl<T: Codec> Codec for Option<T> {
    fn encode(&self, writer: &mut Writer) {
        match self {
            None => writer.u8(0),
            Some(value) => {
                writer.u8(1);
                value.encode(writer);
            }
        }
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        match bool::decode(reader)? {
            false => Ok(None),
            true => Ok(Some(T::decode(reader)?)),
        }
    }
}

impl<A: Codec, B: Codec> Codec for (A, B) {
    fn encode(&self, writer: &mut Writer) {
        self.0.encode(writer);
        self.1.encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok((A::decode(reader)?, B::decode(reader)?))
    }
}

impl<K: Codec + Ord + Hash, V: Codec> Codec for HashMap<K, V> {
    fn encode(&self, writer: &mut Writer) {
        let mut entries: Vec<(&K, &V)> = self.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        entries.len().encode(writer);
        for (key, value) in entries {
            key.encode(writer);
            value.encode(writer);
        }
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok(Vec::<(K, V)>::decode(reader)?.into_iter().collect())
    }
}

impl<K: Codec + Ord + Hash> Codec for HashSet<K> {
    fn encode(&self, writer: &mut Writer) {
        let mut keys: Vec<&K> = self.iter().collect();
        keys.sort();
        keys.len().encode(writer);
        for key in keys {
            key.encode(writer);
        }
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok(Vec::<K>::decode(reader)?.into_iter().collect())
    }
}

// ----- Ids -----

macro_rules! codec_id {
    ($($ty:ty),*) => {$(
        impl Codec for $ty {
            fn encode(&self, writer: &mut Writer) {
                self.index().encode(writer);
            }
            fn decode(reader: &mut Reader) -> Result<Self, String> {
                Ok(<$ty>::from_index(u32::decode(reader)?))
            }
        }
    )*};
}

codec_id!(SymbolId, NamespaceId, TypeId);

/// A compiled program holds no object of the heap: the heap is made when
/// the program starts. A `Push` of a handle would be a bug of the compiler.
impl Codec for Handle {
    fn encode(&self, _: &mut Writer) {
        unreachable!("the compiler puts no object of the heap in the code")
    }
    fn decode(_: &mut Reader) -> Result<Self, String> {
        Err("it holds an object of the heap".into())
    }
}

/// The types listed in a fixed table, `Number::ALL` and
/// `BuiltinError::ALL`, are written as their position in it.
macro_rules! codec_listed {
    ($($ty:ty),*) => {$(
        impl Codec for $ty {
            fn encode(&self, writer: &mut Writer) {
                let position = <$ty>::ALL.iter().position(|(item, _)| item == self);
                writer.u8(position.expect("every value is listed") as u8);
            }
            fn decode(reader: &mut Reader) -> Result<Self, String> {
                let position = reader.u8()? as usize;
                <$ty>::ALL
                    .get(position)
                    .map(|(item, _)| *item)
                    .ok_or_else(|| format!("it holds an unknown {}", stringify!($ty)))
            }
        }
    )*};
}

codec_listed!(Number, BuiltinError);

/// The table of types: every type in the order of its id. Reading interns
/// them again in that order, so each gets back its id; a type listed twice
/// would get the id of the first, which only a damaged file can hold.
impl Codec for TypeTable {
    fn encode(&self, writer: &mut Writer) {
        self.all().to_vec().encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        let mut table = TypeTable::default();
        for (position, ty) in Vec::<Type>::decode(reader)?.into_iter().enumerate() {
            if table.intern(ty).index() as usize != position {
                return Err("it lists a type twice".into());
            }
        }
        Ok(table)
    }
}

// ----- Structs and enums, from the list of their fields -----

/// Both directions of a struct, fields in the order listed.
macro_rules! codec_struct {
    ($ty:ident { $($field:ident),* $(,)? }) => {
        impl Codec for $ty {
            fn encode(&self, writer: &mut Writer) {
                $(self.$field.encode(writer);)*
            }
            fn decode(reader: &mut Reader) -> Result<Self, String> {
                // Struct fields are evaluated in the order written, which
                // is the order `encode` wrote them in.
                Ok($ty { $($field: Codec::decode(reader)?),* })
            }
        }
    };
}

/// Both directions of an enum: each variant with its tag and the names of
/// its fields, `(a, b)` for a tuple variant, `{ a, b }` for a struct one.
/// Tags are part of the format: a new variant takes a new tag, and an old
/// tag keeps its meaning.
macro_rules! codec_enum {
    ($ty:ident { $($tag:literal => $variant:ident
        $(( $($item:ident),* ))?
        $({ $($field:ident),* })?
    ),* $(,)? }) => {
        impl Codec for $ty {
            fn encode(&self, writer: &mut Writer) {
                match self {
                    $($ty::$variant $(( $($item),* ))? $({ $($field),* })? => {
                        writer.u8($tag);
                        $($($item.encode(writer);)*)?
                        $($($field.encode(writer);)*)?
                    })*
                }
            }
            fn decode(reader: &mut Reader) -> Result<Self, String> {
                Ok(match reader.u8()? {
                    $($tag => $ty::$variant
                        $(( $({ let $item = Codec::decode(reader)?; $item }),* ))?
                        $({ $($field: Codec::decode(reader)?),* })?,)*
                    tag => return Err(format!("it holds an unknown {} {tag}", stringify!($ty))),
                })
            }
        }
    };
}

impl Codec for Span {
    fn encode(&self, writer: &mut Writer) {
        let (start, end) = match writer.strip_positions {
            true => (0, 0),
            false => (self.start, self.end),
        };
        start.encode(writer);
        end.encode(writer);
    }
    fn decode(reader: &mut Reader) -> Result<Self, String> {
        Ok(Span {
            start: Codec::decode(reader)?,
            end: Codec::decode(reader)?,
        })
    }
}

codec_enum!(BinaryOperator {
    0 => Or, 1 => And, 2 => Equal, 3 => NotEqual, 4 => Less, 5 => LessEqual, 6 => Greater,
    7 => GreaterEqual, 8 => Range, 9 => Add, 10 => Subtract, 11 => Multiply, 12 => Divide,
    13 => Remainder,
});

// The checker's tables.

codec_enum!(Visibility { 0 => Private, 1 => Protected, 2 => Internal, 3 => Public });

codec_struct!(Symbol {
    name,
    kind,
    visibility,
    site,
    parent
});

codec_enum!(SymbolKind {
    0 => Namespace(namespace),
    1 => Class(info),
    2 => Interface(info),
    3 => Enum(info),
    4 => EnumValue,
    5 => Function,
    6 => Method,
    7 => Field,
    8 => Property,
    9 => Indexer,
    10 => Const,
    11 => TypeParameter,
    12 => Variable,
    13 => Parameter,
    14 => BuiltinType,
});

codec_struct!(ClassInfo {
    type_parameters,
    members,
    base,
    interfaces,
    is_struct,
    is_open
});

codec_struct!(Namespace {
    name,
    symbol,
    declarations
});

codec_struct!(Signature {
    type_parameters,
    parameters,
    result,
    params,
    throws,
    is_static
});

codec_enum!(Type {
    0 => Int,
    1 => Float,
    2 => Sized(number),
    3 => Bool,
    4 => Char,
    5 => String,
    6 => Range,
    7 => Error,
    8 => BuiltinError(class),
    9 => Type,
    10 => Object,
    11 => List(element),
    12 => Tuple(elements),
    13 => Result(inside),
    14 => Function { parameters, result, throws },
    15 => Nullable(inner),
    16 => Class { symbol, arguments },
    17 => Interface { symbol, arguments },
    18 => Enum(symbol),
    19 => Parameter(symbol),
    20 => Anonymous(fields),
    21 => Nothing,
    22 => Null,
    23 => Unknown,
});

// The machine's index of declarations.

codec_struct!(FunctionData {
    is_static,
    has_body,
    parameters
});

codec_struct!(ConstructorData {
    takes_nothing,
    calls_base,
    params
});

codec_struct!(ClassData {
    constructors,
    slots,
    slot_of,
    shown,
    initialized,
    written_base
});

codec_struct!(Index {
    functions,
    classes,
    fields,
    properties,
    constants,
    enums,
    named_types,
    natives,
    native_classes
});

codec_struct!(Common {
    int,
    float,
    bool,
    char,
    string,
    range,
    error,
    type_,
    object,
    null,
    strings
});

// The compiled code.

codec_enum!(Value {
    0 => Null,
    1 => Bool(value),
    2 => Int(value),
    3 => Float(value),
    4 => Sized(number, value),
    5 => Float32(value),
    6 => Char(value),
    7 => Range(start, end),
    8 => Type(ty),
    9 => Enum(symbol),
    10 => Function(symbol),
    11 => Object(handle),
    12 => Unset,
});

codec_enum!(Code {
    0 => Script,
    1 => Function(symbol),
    2 => Constructor(class),
    3 => Getter(symbol),
    4 => Setter(symbol),
    5 => Lambda,
    6 => Value(symbol),
});

codec_enum!(StoreAs {
    0 => Declared(ty),
    1 => Element(ty),
    2 => Item(ty, position),
    3 => Field(ty, position),
    4 => ReturnItem(position),
});

codec_enum!(Piece { 0 => Text(text), 1 => Value });

codec_enum!(Owner { 0 => Symbol(symbol), 1 => Parameter(symbol) });

codec_struct!(MemberInfo {
    member,
    name,
    ty,
    called
});

codec_struct!(NewInfo {
    ty,
    constructor,
    arguments,
    last_argument,
    span
});

codec_struct!(CallInfo {
    target,
    arguments,
    type_arguments,
    last_argument,
    site,
    name,
    ty,
    deferred
});

codec_enum!(CallTarget {
    0 => Function(symbol),
    1 => Method(symbol),
    2 => BaseMethod(symbol),
    3 => StaticOf(owner, symbol),
    4 => Value,
    5 => Native(owner),
    6 => AnonymousOrNative,
    7 => Base { class, constructor },
});

codec_enum!(Capture { 0 => Local(slot), 1 => Capture(position) });

codec_struct!(Parameter {
    symbol,
    slot,
    boxed,
    store
});

codec_struct!(Unit {
    code,
    file,
    class,
    result,
    coerces_result,
    parameters,
    slots,
    captures,
    ops,
    spans,
    debug
});

codec_struct!(StatementStart { pc, span });

codec_struct!(LocalVariable {
    symbol,
    slot,
    boxed,
    from,
    to
});

codec_struct!(DebugInfo {
    statements,
    locals,
    captured
});

codec_struct!(Compiled {
    units,
    script,
    functions,
    constructors,
    getters,
    setters,
    values,
    globals,
    global_symbols
});

codec_enum!(Op {
    0 => Push(value),
    1 => Integer(number, ty),
    2 => TypeValue(ty),
    3 => BoundType(symbol),
    4 => Pop,
    5 => Dup,
    6 => Swap,
    7 => Pick(depth),
    8 => GetLocal(slot),
    9 => SetLocal(slot),
    10 => NewCell(slot),
    11 => GetCell(slot),
    12 => SetCell(slot),
    13 => GetCapture(position),
    14 => SetCapture(position),
    15 => GetGlobal(position),
    16 => SetGlobal(position),
    17 => This,
    18 => Store(how),
    19 => Coerce(ty),
    20 => Constant(symbol),
    21 => StaticField(symbol),
    22 => StaticProperty(symbol),
    23 => ReadMember(symbol),
    24 => Member(info),
    25 => BaseMember(info),
    26 => StaticMember(info, owner),
    27 => WriteMember { member, receiver },
    28 => AnonymousField(name),
    29 => SetAnonymousField(name),
    30 => Index(span),
    31 => SetIndex(span),
    32 => Not,
    33 => Negate(span),
    34 => Binary(operator, span),
    35 => Equals(span),
    36 => NoArm(span),
    37 => DynamicType,
    38 => ToText(span),
    39 => Concat(pieces),
    40 => MakeList(count, ty),
    41 => MakeTuple(count, ty),
    42 => MakeAnonymous(count, ty),
    43 => MakeReturnTuple(count),
    44 => TupleItem(position),
    45 => Closure(unit, ty),
    46 => New(info),
    47 => Initializer(ty),
    48 => Jump(target),
    49 => JumpIfFalse(target),
    50 => JumpIfFalseOrPop(target),
    51 => JumpIfTrueOrPop(target),
    52 => IterStart { slot, span },
    53 => IterNext { slot, exit, pair, span },
    54 => Call(info),
    55 => Return,
    56 => PushHandler(target),
    57 => PopHandler,
    58 => Throw(span),
    59 => ThrowCaught,
    60 => CatchTest { ty, otherwise },
    61 => Catch,
    62 => PopCaught,
    63 => Rethrow,
    64 => TryValue { ty, inner },
    65 => TryError(ty),
    66 => IsType(ty),
});
