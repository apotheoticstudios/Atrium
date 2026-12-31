//! Compiled scripts of Skyrim (`.pex`), as far as running them needs it.
//! <https://en.uesp.net/wiki/Skyrim_Mod:Compiled_Script_File_Format>
use std::collections::HashMap;
use std::rc::Rc;

/// A name of the language, in lower case, because upper and lower case do not matter there.
pub type Name = Rc<str>;

pub struct Script {
    pub name: Name,
    pub parent: Name,
    /// What each variable is, and what it has from the start.
    pub variables: Vec<(Name, Name, Arg)>,
    pub properties: HashMap<Name, Property>,
    pub states: HashMap<Name, HashMap<Name, Rc<Function>>>,
}

pub enum Property {
    /// The variable that has its value.
    Auto(Name),
    Handlers(Option<Rc<Function>>, Option<Rc<Function>>),
}

#[derive(Default)]
pub struct Function {
    pub native: bool,
    /// The parameters come first. Each has a name and a type.
    pub locals: Vec<(Name, Name)>,
    pub parameters: usize,
    pub code: Vec<(Op, Vec<Arg>)>,
}

#[derive(Clone, Debug)]
pub enum Arg {
    None,
    /// The place in `locals`.
    Local(usize),
    /// A variable of the script, or a name.
    Name(Name),
    Text(Rc<str>),
    Int(i32),
    Float(f32),
    Bool(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[rustfmt::skip]
pub enum Op {
    Nop, AddInt, AddFloat, SubInt, SubFloat, MulInt, MulFloat, DivInt, DivFloat, Mod, Not, NegInt,
    NegFloat, Assign, Cast, Equal, Less, LessEqual, Greater, GreaterEqual, Jump, JumpIf, JumpIfNot,
    Call, CallParent, CallStatic, Return, Join, Get, Set, NewArray, Length, Element, SetElement,
    Find, FindLast,
}

/// Each with the number of its arguments. Calls have more after them.
#[rustfmt::skip]
const OPS: [(Op, usize); 36] = [
    (Op::Nop, 0), (Op::AddInt, 3), (Op::AddFloat, 3), (Op::SubInt, 3), (Op::SubFloat, 3),
    (Op::MulInt, 3), (Op::MulFloat, 3), (Op::DivInt, 3), (Op::DivFloat, 3), (Op::Mod, 3),
    (Op::Not, 2), (Op::NegInt, 2), (Op::NegFloat, 2), (Op::Assign, 2), (Op::Cast, 2),
    (Op::Equal, 3), (Op::Less, 3), (Op::LessEqual, 3), (Op::Greater, 3), (Op::GreaterEqual, 3),
    (Op::Jump, 1), (Op::JumpIf, 2), (Op::JumpIfNot, 2), (Op::Call, 3), (Op::CallParent, 2),
    (Op::CallStatic, 3), (Op::Return, 1), (Op::Join, 3), (Op::Get, 3), (Op::Set, 3),
    (Op::NewArray, 2), (Op::Length, 2), (Op::Element, 3), (Op::SetElement, 3), (Op::Find, 4),
    (Op::FindLast, 4),
];

pub fn name(text: &str) -> Name {
    text.to_lowercase().into()
}

/// Reads from the front, and stops with `None` at the end. All numbers here are big-endian.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(size)?;
        self.0 = rest;
        Some(part)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Option<usize> {
        self.array().map(|bytes| u16::from_be_bytes(bytes).into())
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_be_bytes)
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let size = self.u16()?;
        self.take(size)
    }

    fn many<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.u16()?;
        (0..count).map(|_| one(self)).collect()
    }
}

/// `None` if it is damaged, or not for Skyrim.
pub fn read(bytes: &[u8]) -> Option<Script> {
    let mut bytes = Bytes(bytes);
    if bytes.u32()? != 0xFA57_C0DE || bytes.u8()? != 3 {
        return None;
    }
    // The rest of the version, the game and the time.
    bytes.take(1 + 2 + 8)?;
    // The file, the user and the computer that made it.
    for _ in 0..3 {
        bytes.text()?;
    }
    let texts = bytes.many(|bytes| Some(text(bytes.text()?)))?;
    if bytes.u8()? != 0 {
        bytes.take(8)?;
        bytes.many(|bytes| {
            bytes.take(7)?;
            bytes.many(|bytes| bytes.u16())
        })?;
    }
    // The names of the flags.
    bytes.many(|bytes| bytes.take(3))?;
    let mut file = File {
        names: texts.iter().map(|text| name(text)).collect(),
        texts,
    };
    // There is always one script in a file.
    (bytes.u16()? > 0).then_some(())?;
    file.script(&mut bytes)
}

/// Texts are in UTF-8, or in the encoding of the author's Windows.
pub fn text(bytes: &[u8]) -> Rc<str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => atrium_plugins::file::text(bytes).into(),
    }
}

struct File {
    texts: Vec<Rc<str>>,
    names: Vec<Name>,
}

impl File {
    fn name(&self, bytes: &mut Bytes) -> Option<Name> {
        self.names.get(bytes.u16()?).cloned()
    }

    fn script(&mut self, bytes: &mut Bytes) -> Option<Script> {
        let name = self.name(bytes)?;
        bytes.take(4)?;
        let parent = self.name(bytes)?;
        // Its help, flags and first state. SkyUI never starts a menu in another one.
        bytes.take(2 + 4 + 2)?;
        let variables = bytes.many(|bytes| {
            let (name, kind) = (self.name(bytes)?, self.name(bytes)?);
            bytes.take(4)?;
            Some((name, kind, self.arg(bytes, &[])?))
        })?;
        let properties = bytes.many(|bytes| {
            let name = self.name(bytes)?;
            bytes.take(2 + 2 + 4)?;
            let flags = bytes.u8()?;
            if flags & 4 != 0 {
                return Some((name, Property::Auto(self.name(bytes)?)));
            }
            let mut handler = |bit| match flags & bit {
                0 => Some(None),
                _ => self.function(bytes).map(|it| Some(Rc::new(it))),
            };
            Some((name, Property::Handlers(handler(1)?, handler(2)?)))
        })?;
        let states = bytes.many(|bytes| {
            let state = self.name(bytes)?;
            let functions = bytes.many(|bytes| {
                let name = self.name(bytes)?;
                Some((name, Rc::new(self.function(bytes)?)))
            })?;
            Some((state, functions.into_iter().collect()))
        })?;
        Some(Script {
            name,
            parent,
            variables,
            properties: properties.into_iter().collect(),
            states: states.into_iter().collect(),
        })
    }

    fn function(&self, bytes: &mut Bytes) -> Option<Function> {
        // What it returns, its help, and flags of the user.
        bytes.take(2 + 2 + 4)?;
        let native = bytes.u8()? & 2 != 0;
        let mut typed = |bytes: &mut Bytes| Some((self.name(bytes)?, self.name(bytes)?));
        let mut locals = bytes.many(&mut typed)?;
        let parameters = locals.len();
        locals.extend(bytes.many(typed)?);
        let code = bytes.many(|bytes| {
            let &(op, count) = OPS.get(usize::from(bytes.u8()?))?;
            let mut args = Vec::with_capacity(count);
            for _ in 0..count {
                args.push(self.arg(bytes, &locals)?);
            }
            if matches!(op, Op::Call | Op::CallParent | Op::CallStatic) {
                let Arg::Int(more) = self.arg(bytes, &[])? else {
                    return None;
                };
                for _ in 0..more {
                    args.push(self.arg(bytes, &locals)?);
                }
            }
            Some((op, args))
        })?;
        Some(Function {
            native,
            locals,
            parameters,
            code,
        })
    }

    fn arg(&self, bytes: &mut Bytes, locals: &[(Name, Name)]) -> Option<Arg> {
        Some(match bytes.u8()? {
            0 => Arg::None,
            1 => {
                let name = self.name(bytes)?;
                match locals.iter().position(|(local, _)| *local == name) {
                    Some(at) => Arg::Local(at),
                    None => Arg::Name(name),
                }
            }
            2 => Arg::Text(self.texts.get(bytes.u16()?)?.clone()),
            3 => Arg::Int(bytes.u32()? as i32),
            4 => Arg::Float(f32::from_bits(bytes.u32()?)),
            5 => Arg::Bool(bytes.u8()? != 0),
            _ => return None,
        })
    }
}
