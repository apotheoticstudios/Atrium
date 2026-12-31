//! Runs the scripts of a menu of SkyUI far enough to see its pages, without the game.
//!
//! What only the game knows, such as the health of the player, is `Unknown`, and stays so in all
//! that is made of it. Nothing here writes a file or starts anything.
use crate::papyrus::{Arg, Function, Name, Op, Property, Script, name};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The base of all menus. It belongs to SkyUI, and `base` does its work.
pub const MENU: &str = "ski_configbase";

/// So much can one function do before it is given up, such as one that waits for something forever.
const STEPS: usize = 200_000;
/// So much can a script do at the start of the game.
const START: usize = 20_000;
const DEPTH: usize = 60;
const LINES: usize = 128;

/// The plugin that a form is from, in lower case, and its number there.
pub type FormId = (Name, u32);

#[derive(Clone, Debug)]
pub enum Value {
    None,
    Unknown,
    Int(i32),
    Float(f32),
    Bool(bool),
    /// A bool that depends on the page that is open.
    Here(bool),
    Text(Rc<str>),
    Array(Rc<RefCell<Vec<Value>>>),
    Form(FormId),
    Object(Rc<Object>),
}

#[derive(Debug)]
pub struct Object {
    class: Name,
    form: Option<FormId>,
    state: RefCell<Name>,
    variables: RefCell<HashMap<Name, Value>>,
    /// The type of each variable.
    kinds: HashMap<Name, Name>,
}

impl Value {
    pub fn array(values: Vec<Self>) -> Self {
        Self::Array(Rc::new(RefCell::new(values)))
    }

    /// Whether nobody can know what it is.
    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown)
    }

    pub fn int(&self) -> i32 {
        match self {
            Self::Int(number) => *number,
            Self::Float(number) => *number as i32,
            Self::Bool(on) | Self::Here(on) => i32::from(*on),
            Self::Text(text) => text.trim().parse::<f32>().map_or(0, |number| number as i32),
            _ => 0,
        }
    }

    pub fn float(&self) -> f32 {
        match self {
            Self::Float(number) => *number,
            Self::Text(text) => text.trim().parse().unwrap_or(0.0),
            other => other.int() as f32,
        }
    }

    pub fn bool(&self) -> bool {
        match self {
            Self::None | Self::Unknown => false,
            Self::Int(number) => *number != 0,
            Self::Float(number) => *number != 0.0,
            Self::Bool(on) | Self::Here(on) => *on,
            Self::Text(text) => !text.is_empty(),
            Self::Array(all) => !all.borrow().is_empty(),
            Self::Form(_) | Self::Object(_) => true,
        }
    }

    pub fn text(&self) -> Rc<str> {
        match self {
            Self::Text(text) => text.clone(),
            Self::Int(number) => number.to_string().into(),
            Self::Float(number) => format!("{number:.6}").into(),
            Self::Bool(on) | Self::Here(on) => if *on { "True" } else { "False" }.into(),
            Self::None => "None".into(),
            _ => "".into(),
        }
    }

    fn form(&self) -> Option<&FormId> {
        match self {
            Self::Form(form) => Some(form),
            Self::Object(object) => object.form.as_ref(),
            _ => None,
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(one), Self::Text(two)) => one.to_lowercase() == two.to_lowercase(),
            (Self::Array(one), Self::Array(two)) => Rc::ptr_eq(one, two),
            (Self::Bool(one) | Self::Here(one), two) | (two, Self::Bool(one) | Self::Here(one)) => {
                *one == two.bool()
            }
            (Self::None, Self::None) => true,
            (Self::Int(_) | Self::Float(_), Self::Int(_) | Self::Float(_)) => {
                self.float() == other.float()
            }
            // An empty list is nothing.
            (Self::Array(all), Self::None) | (Self::None, Self::Array(all)) => {
                all.borrow().is_empty()
            }
            _ => self.form().is_some() && self.form() == other.form(),
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

/// What a variable of this type has before anybody gives it something.
fn empty(kind: &str) -> Value {
    match kind {
        "int" => Value::Int(0),
        "float" => Value::Float(0.0),
        "bool" => Value::Bool(false),
        "string" => "".into(),
        _ => Value::None,
    }
}

/// An alias has no ID of its own, so it has the one of its quest and a name that no plugin can have.
pub fn alias_of(quest: &FormId, alias: u32) -> FormId {
    (format!("{}|{alias}", quest.0).into(), quest.1)
}

/// The quest of an alias, and anything else is its own.
fn quest_of(form: &FormId) -> FormId {
    let plugin = form.0.split('|').next().unwrap_or_default();
    (plugin.into(), form.1)
}

/// What the plugins and the archives say, for the scripts.
pub trait World {
    fn script(&self, name: &str) -> Option<Rc<Script>>;
    /// The scripts of a form, with the values that its plugin gives them.
    fn scripts_of(&self, form: &FormId) -> Vec<(Name, Vec<(Name, Value)>)>;
    /// The value of a global variable.
    fn global(&self, form: &FormId) -> Option<f32>;
    fn quest(&self, editor_id: &str) -> Option<FormId>;
    /// Whether a quest starts with a new game.
    fn starts(&self, form: &FormId) -> bool;
    /// An alias of a quest, by what this function of a quest takes.
    fn alias(&self, quest: &FormId, function: &str, which: &Value) -> Option<FormId>;
    /// The key that the game has for something, such as `forward`.
    fn key(&self, event: &str) -> Option<u32>;
    /// The place of a plugin in the list, if it is there.
    fn plugin(&self, name: &str) -> Option<usize>;
}

/// It did too much, or went too deep.
#[derive(Debug)]
pub struct Stop;
type Done<T> = Result<T, Stop>;

/// One line of a page, as SkyUI keeps it.
#[derive(Clone)]
pub struct Line {
    pub kind: Kind,
    pub text: Value,
    /// What is at the right as a text, or the form of a number.
    pub shown: Value,
    pub number: Value,
    pub flags: i32,
    /// The state of the script that is about this line, or nothing.
    pub state: Name,
    /// The place of the one that the menu fills before it, in the same row or column.
    pub after: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Header,
    Text,
    Toggle,
    Slider,
    Menu,
    Color,
    Key,
    Input,
}

/// What the small window for an option was told.
#[derive(Default)]
pub struct Asked {
    pub slider: [Option<Value>; 5],
    pub entries: Vec<Value>,
    pub preset: Option<Value>,
}

/// A place in the code where a condition decides which lines or pages there are.
pub type Fork = (usize, usize);

pub struct Machine<'a> {
    world: &'a dyn World,
    objects: HashMap<(FormId, Name), Rc<Object>>,
    globals: HashMap<FormId, Value>,
    /// The places where the answer is taken the other way round.
    others: &'a [Fork],
    /// All of them that it came to, in this order.
    pub forks: Vec<Fork>,
    seen: HashSet<Fork>,
    /// Whether a function adds lines or pages, itself or through others. By its place in memory.
    adding: HashMap<usize, bool>,
    /// The page that is open.
    open: Rc<str>,
    /// What is left of [`STEPS`].
    steps: usize,
    /// All that it did before.
    pub done: usize,
    depth: usize,
    // What SkyUI keeps for the open menu.
    page: i32,
    lines: Vec<Option<Line>>,
    cursor: i32,
    fill: i32,
    info: Value,
    asked: Asked,
    /// The menu wants to know something first, or makes its page again.
    is_asking: bool,
    is_old: bool,
}

impl<'a> Machine<'a> {
    pub fn new(world: &'a dyn World, others: &'a [Fork]) -> Self {
        Self {
            world,
            objects: HashMap::new(),
            globals: HashMap::new(),
            others,
            forks: Vec::new(),
            seen: HashSet::new(),
            adding: HashMap::new(),
            open: "".into(),
            steps: STEPS,
            done: 0,
            depth: 0,
            page: 0,
            lines: Vec::new(),
            cursor: 0,
            fill: 1,
            info: Value::None,
            asked: Asked::default(),
            is_asking: false,
            is_old: false,
        }
    }

    /// The script of this class, or of one that is made from it, that a form has.
    pub fn object(&mut self, form: &FormId, class: &str) -> Option<Rc<Object>> {
        let mut scripts = self.world.scripts_of(form).into_iter();
        let (own, values) = scripts.find(|(own, _)| self.is_a(own, class))?;
        let key = (form.clone(), own.clone());
        if let Some(object) = self.objects.get(&key) {
            return Some(object.clone());
        }
        let (mut variables, mut kinds) = (HashMap::new(), HashMap::new());
        for script in self.chain(&own) {
            for (name, kind, value) in &script.variables {
                let value = match value {
                    Arg::Int(number) if &**kind == "float" => Value::Float(*number as f32),
                    Arg::Int(number) => Value::Int(*number),
                    Arg::Float(number) => Value::Float(*number),
                    Arg::Bool(on) => Value::Bool(*on),
                    Arg::Text(text) => Value::Text(text.clone()),
                    _ => empty(kind),
                };
                variables.entry(name.clone()).or_insert(value);
                kinds.entry(name.clone()).or_insert(kind.clone());
            }
        }
        let object = Rc::new(Object {
            class: own.clone(),
            form: Some(form.clone()),
            state: RefCell::new("".into()),
            variables: RefCell::new(variables),
            kinds,
        });
        self.objects.insert(key, object.clone());
        for (property, value) in values {
            let place = self.chain(&own).find_map(|script| {
                Some(match script.properties.get(&property)? {
                    Property::Auto(variable) => variable.clone(),
                    Property::Handlers(..) => property.clone(),
                })
            });
            let place = place.unwrap_or_else(|| variable(&property));
            object.variables.borrow_mut().insert(place, value);
        }
        // Whoever reads a menu starts it. All others have done this long before.
        if !self.is_menu(&own) && self.has_started(form) {
            let (depth, steps) = (self.depth, self.steps);
            self.steps = steps.min(START);
            let _ = self.call(&object, "oninit", Vec::new());
            self.done += steps.min(START) - self.steps;
            (self.depth, self.steps) = (depth, steps);
        }
        Some(object)
    }

    /// Whether it is there before anybody can open a menu. The quest of a menu always is.
    fn has_started(&self, form: &FormId) -> bool {
        let quest = quest_of(form);
        let mut scripts = self.world.scripts_of(&quest).into_iter();
        self.world.starts(&quest) || scripts.any(|(class, _)| self.is_menu(&class))
    }

    /// The scripts from this one down to the base, as far as they are there.
    fn chain(&self, class: &str) -> impl Iterator<Item = Rc<Script>> + use<'a> {
        let world = self.world;
        let next = move |script: &Rc<Script>| world.script(&script.parent);
        // A damaged one could be its own parent.
        std::iter::successors(world.script(class), next).take(20)
    }

    fn is_a(&self, own: &str, class: &str) -> bool {
        own == class || self.chain(own).any(|script| &*script.parent == class)
    }

    pub fn is_menu(&self, class: &str) -> bool {
        self.is_a(class, MENU)
    }

    /// Calls what the script has under this name, for its state. `None` if it has nothing.
    fn look(&self, class: &str, state: &str, function: &str) -> Option<(Name, Rc<Function>)> {
        let states: &[&str] = if state.is_empty() {
            &[""]
        } else {
            &[state, ""]
        };
        states.iter().find_map(|state| {
            self.chain(class).find_map(|script| {
                let found = script.states.get(*state)?.get(function)?;
                Some((script.name.clone(), found.clone()))
            })
        })
    }

    pub fn call(&mut self, object: &Rc<Object>, function: &str, args: Vec<Value>) -> Done<Value> {
        let state = object.state.borrow().clone();
        match self.look(&object.class, &state, function) {
            Some((class, found))
                if !found.native && !matches!(function, "gotostate" | "getstate") =>
            {
                self.run(Some(object), &class, &found, args)
            }
            _ => self.base(object, function, args),
        }
    }

    fn run(
        &mut self,
        me: Option<&Rc<Object>>,
        class: &str,
        function: &Rc<Function>,
        args: Vec<Value>,
    ) -> Done<Value> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err(Stop);
        }
        let mut locals: Vec<_> = function
            .locals
            .iter()
            .map(|(_, kind)| empty(kind))
            .collect();
        for (local, arg) in locals.iter_mut().zip(args).take(function.parameters) {
            *local = arg;
        }
        let mut frame = Frame {
            me,
            function,
            locals,
            class,
        };
        let mut at = 0;
        let mut result = Value::None;
        while let Some((op, args)) = function.code.get(at) {
            self.steps = self.steps.checked_sub(1).ok_or(Stop)?;
            let mut to = at as i64 + 1;
            match op {
                Op::Return => {
                    result = frame.get(&args[0]);
                    break;
                }
                Op::Jump => to = at as i64 + i64::from(jump(&args[0])),
                Op::JumpIf | Op::JumpIfNot => {
                    let end = at as i64 + i64::from(jump(&args[1]));
                    let on = self.decide(&frame, frame.get(&args[0]), at, end);
                    if on == (*op == Op::JumpIf) {
                        to = end;
                    }
                }
                _ => self.step(&mut frame, *op, args)?,
            }
            at = usize::try_from(to).map_err(|_| Stop)?;
        }
        self.depth -= 1;
        Ok(result)
    }

    /// Whether a condition holds, or is said to. `end` is where it goes on if it does not.
    fn decide(&mut self, frame: &Frame, value: Value, at: usize, end: i64) -> bool {
        let function = frame.function;
        let is_loop = usize::try_from(end - 1)
            .ok()
            .and_then(|last| function.code.get(last));
        let is_loop = is_loop.is_some_and(|(op, args)| *op == Op::Jump && jump(&args[0]) < 0);
        // Another page has other lines, and a loop ends at some time.
        if matches!(value, Value::Here(_)) || is_loop || !self.adds(frame.class, function, 0) {
            return value.bool();
        }
        let fork = (std::ptr::from_ref(function) as usize, at);
        if self.seen.insert(fork) {
            self.forks.push(fork);
        }
        value.bool() != self.others.contains(&fork)
    }

    fn adds(&mut self, class: &str, function: &Function, depth: usize) -> bool {
        let key = std::ptr::from_ref(function) as usize;
        if let Some(known) = self.adding.get(&key) {
            return *known;
        }
        // It can call itself.
        self.adding.insert(key, false);
        let of_pages = |arg: &Arg| matches!(arg, Arg::Name(name) if matches!(&**name, "::pages_var" | "pages"));
        let mut calls = Vec::new();
        let found = function
            .code
            .iter()
            .any(|(op, args)| match (op, &args[..]) {
                (Op::Call, [Arg::Name(name), ..])
                    if name.starts_with("add") && name.contains("option") =>
                {
                    true
                }
                (Op::Assign | Op::Set | Op::SetElement, [first, ..]) if of_pages(first) => true,
                (Op::Call, [Arg::Name(name), Arg::Name(me), ..]) if &**me == "self" => {
                    calls.push((class.into(), name.clone()));
                    false
                }
                (Op::CallParent, [Arg::Name(name), ..]) => {
                    calls.push((class.into(), name.clone()));
                    false
                }
                (Op::CallStatic, [Arg::Name(other), Arg::Name(name), ..]) => {
                    calls.push((other.clone(), name.clone()));
                    false
                }
                _ => false,
            });
        let found = found
            || depth < 8
                && calls.iter().any(|(class, name): &(Name, Name)| {
                    let called = self
                        .look(class, "", name)
                        .filter(|(_, called)| !called.native);
                    called.is_some_and(|(class, called)| self.adds(&class, &called, depth + 1))
                });
        self.adding.insert(key, found);
        found
    }

    fn step(&mut self, frame: &mut Frame, op: Op, args: &[Arg]) -> Done<()> {
        let get = |at: usize| frame.get(&args[at]);
        let (to, value) = match op {
            Op::Nop | Op::Return | Op::Jump | Op::JumpIf | Op::JumpIfNot => return Ok(()),
            Op::Assign => (0, get(1)),
            Op::Cast => (0, self.cast(get(1), &frame.kind(&args[0]))),
            Op::Not => (
                0,
                known([get(1)], |[a]| match a {
                    Value::Here(on) => Value::Here(!on),
                    a => Value::Bool(!a.bool()),
                }),
            ),
            Op::NegInt => (0, known([get(1)], |[a]| Value::Int(a.int().wrapping_neg()))),
            Op::NegFloat => (0, known([get(1)], |[a]| Value::Float(-a.float()))),
            Op::Get => {
                let (property, object) = (frame.name(&args[0]), get(1));
                (2, self.property(&object, &property)?)
            }
            Op::Set => {
                let (property, object, value) = (frame.name(&args[0]), get(1), get(2));
                return self.set_property(&object, &property, value);
            }
            Op::NewArray => {
                let kind = frame.kind(&args[0]);
                let size = get(1).int().clamp(0, 1024) as usize;
                let one = empty(kind.trim_end_matches("[]"));
                (0, Value::array(vec![one; size]))
            }
            Op::Length => (
                0,
                match get(1) {
                    Value::Array(all) => Value::Int(all.borrow().len() as i32),
                    Value::Unknown => Value::Unknown,
                    _ => Value::Int(0),
                },
            ),
            Op::Element => {
                let nothing = empty(&frame.kind(&args[0]));
                (
                    0,
                    match (get(1), get(2)) {
                        (_, Value::Unknown) | (Value::Unknown, _) => Value::Unknown,
                        (Value::Array(all), at) => {
                            let at = usize::try_from(at.int()).ok();
                            at.and_then(|at| all.borrow().get(at).cloned())
                                .unwrap_or(nothing)
                        }
                        _ => nothing,
                    },
                )
            }
            Op::SetElement => {
                if let (Value::Array(all), at) = (get(0), get(1))
                    && !at.is_unknown()
                    && let Ok(at) = usize::try_from(at.int())
                    && let Some(old) = all.borrow_mut().get_mut(at)
                {
                    *old = get(2);
                }
                return Ok(());
            }
            Op::Find | Op::FindLast => (
                1,
                match (get(0), get(2)) {
                    (Value::Unknown, _) | (_, Value::Unknown) => Value::Unknown,
                    (Value::Array(all), wanted) => {
                        let (all, start) = (all.borrow(), get(3).int());
                        let mut places = all.iter().enumerate();
                        let is = |(_, one): &(usize, &Value)| one.is_same(&wanted);
                        let found = if op == Op::Find {
                            places.skip(start.max(0) as usize).find(is)
                        } else {
                            places.rfind(is)
                        };
                        Value::Int(found.map_or(-1, |(at, _)| at as i32))
                    }
                    _ => Value::Int(-1),
                },
            ),
            Op::Call => {
                let (function, object) = (frame.name(&args[0]), get(1));
                let rest = (3..args.len()).map(get).collect();
                (2, self.method(&object, &function, rest)?)
            }
            Op::CallParent => {
                let function = frame.name(&args[0]);
                let rest = (2..args.len()).map(get).collect();
                let Some(me) = frame.me else {
                    return Ok(());
                };
                let parent = self
                    .world
                    .script(frame.class)
                    .map(|script| script.parent.clone());
                let state = me.state.borrow().clone();
                let found = parent.and_then(|parent| self.look(&parent, &state, &function));
                (
                    1,
                    match found {
                        Some((class, found)) if !found.native => {
                            self.run(Some(me), &class, &found, rest)?
                        }
                        _ => self.base(me, &function, rest)?,
                    },
                )
            }
            Op::CallStatic => {
                let (class, function) = (frame.name(&args[0]), frame.name(&args[1]));
                let rest: Vec<_> = (3..args.len()).map(get).collect();
                (2, self.global_function(&class, &function, rest)?)
            }
            Op::Join => (
                0,
                known([get(1), get(2)], |[a, b]| {
                    Value::Text(format!("{}{}", a.text(), b.text()).into())
                }),
            ),
            _ => {
                let both = [get(1), get(2)];
                let is_page = |value: &Value| match value {
                    Value::Text(text) => Rc::ptr_eq(text, &self.open),
                    Value::Here(_) => true,
                    _ => false,
                };
                let is_here = both.iter().any(is_page);
                (
                    0,
                    match known(both, |[a, b]| calculated(op, &a, &b)) {
                        Value::Bool(on) if is_here => Value::Here(on),
                        value => value,
                    },
                )
            }
        };
        frame.set(&args[to], value);
        Ok(())
    }

    fn cast(&mut self, value: Value, kind: &str) -> Value {
        match (kind, value) {
            (_, Value::Unknown) => Value::Unknown,
            ("int", value) => Value::Int(value.int()),
            ("float", value) => Value::Float(value.float()),
            ("bool", Value::Here(on)) => Value::Here(on),
            ("bool", value) => Value::Bool(value.bool()),
            ("string", value) => match value {
                // Its text has the number that the form has in the game.
                Value::Form(_) | Value::Object(_) | Value::Array(_) => Value::Unknown,
                value => Value::Text(value.text()),
            },
            (_, value @ (Value::Form(_) | Value::Object(_))) => {
                if let Value::Object(object) = &value
                    && self.is_a(&object.class, kind)
                {
                    return value;
                }
                let form = value.form().cloned();
                match form {
                    // The kinds that the game has itself, such as a quest.
                    Some(form) if self.world.script(kind).is_none_or(|it| is_of_game(&it)) => {
                        Value::Form(form)
                    }
                    Some(form) => self.object(&form, kind).map_or(Value::None, Value::Object),
                    None => Value::None,
                }
            }
            (_, value) => value,
        }
    }

    fn property(&mut self, object: &Value, property: &str) -> Done<Value> {
        let object = match object {
            Value::Object(object) => object,
            Value::Form(form) if property == "value" => return Ok(self.global(form)),
            Value::Form(form) => {
                match self.owner(form, |script| script.properties.contains_key(property)) {
                    Some(object) => &object.clone(),
                    None => return Ok(Value::Unknown),
                }
            }
            Value::Unknown => return Ok(Value::Unknown),
            _ => return Ok(Value::None),
        };
        let own = |name: &str| object.variables.borrow().get(name).cloned();
        for script in self.chain(&object.class).collect::<Vec<_>>() {
            match script.properties.get(property) {
                Some(Property::Auto(variable)) => return Ok(own(variable).unwrap_or(Value::None)),
                Some(Property::Handlers(Some(get), _)) => {
                    let get = get.clone();
                    return match own(property) {
                        Some(value) => Ok(value),
                        None => self.run(Some(object), &script.name, &get, Vec::new()),
                    };
                }
                _ => (),
            }
        }
        Ok(own(&variable(property)).unwrap_or(match property {
            "option_flag_none" => Value::Int(0),
            "option_flag_disabled" | "left_to_right" => Value::Int(1),
            "option_flag_hidden" | "top_to_bottom" => Value::Int(2),
            "option_flag_with_unmap" => Value::Int(4),
            "currentversion" => Value::Int(0),
            "modname" | "currentpage" => "".into(),
            "pages" => Value::None,
            _ => Value::Unknown,
        }))
    }

    fn set_property(&mut self, object: &Value, property: &str, value: Value) -> Done<()> {
        let object = match object {
            Value::Object(object) => object,
            Value::Form(form) if property == "value" => {
                self.globals.insert(form.clone(), value);
                return Ok(());
            }
            Value::Form(form) => {
                match self.owner(form, |script| script.properties.contains_key(property)) {
                    Some(object) => &object.clone(),
                    None => return Ok(()),
                }
            }
            _ => return Ok(()),
        };
        let mut place = variable(property);
        for script in self.chain(&object.class).collect::<Vec<_>>() {
            match script.properties.get(property) {
                Some(Property::Auto(variable)) => {
                    place = variable.clone();
                    break;
                }
                Some(Property::Handlers(_, Some(set))) => {
                    let set = set.clone();
                    self.run(Some(object), &script.name, &set, vec![value])?;
                    return Ok(());
                }
                _ => (),
            }
        }
        object.variables.borrow_mut().insert(place, value);
        Ok(())
    }

    /// The script of a form that has something. A plugin only names the form.
    fn owner(&mut self, form: &FormId, has: impl Fn(&Script) -> bool) -> Option<Rc<Object>> {
        let mut scripts = self.world.scripts_of(form).into_iter();
        let (class, _) = scripts.find(|(class, _)| self.chain(class).any(|script| has(&script)))?;
        self.object(form, &class)
    }

    fn global(&self, form: &FormId) -> Value {
        let now = self.globals.get(form).cloned();
        let first = || self.world.global(form).map(Value::Float);
        now.or_else(first).unwrap_or(Value::Unknown)
    }

    fn method(&mut self, object: &Value, function: &str, args: Vec<Value>) -> Done<Value> {
        match object {
            Value::Object(object) => self.call(&object.clone(), function, args),
            Value::Form(form) => Ok(match function {
                "getvalue" => self.global(form),
                "getalias" | "getaliasbyname" | "getnthalias" => {
                    let which = args.first().filter(|which| !which.is_unknown());
                    let found = which.and_then(|which| self.world.alias(form, function, which));
                    found.map_or(Value::Unknown, Value::Form)
                }
                "getvalueint" => known([self.global(form)], |[value]| Value::Int(value.int())),
                "setvalue" | "setvalueint" => {
                    let value = args.into_iter().next().unwrap_or(Value::Unknown);
                    self.globals.insert(form.clone(), value);
                    Value::None
                }
                _ => {
                    let has = |script: &Script| {
                        script.states.values().any(|all| all.contains_key(function))
                    };
                    return match self.owner(form, has) {
                        Some(object) => self.call(&object, function, args),
                        None => Ok(Value::Unknown),
                    };
                }
            }),
            Value::Unknown => Ok(Value::Unknown),
            _ => Ok(Value::None),
        }
    }

    /// A function that belongs to no object.
    fn global_function(&mut self, class: &str, function: &str, args: Vec<Value>) -> Done<Value> {
        let arg = |at: usize| args.get(at).cloned().unwrap_or(Value::None);
        if class == "debug" {
            return Ok(Value::None);
        }
        // They keep what the player chose. In the beginning, that is what the script gives as the
        // normal value.
        if matches!(class, "storageutil" | "jsonutil") {
            let is_get = function.starts_with("get") && function.ends_with("value");
            return Ok(match function {
                _ if is_get => arg(2),
                _ if function.starts_with("has") => Value::Bool(false),
                "setintvalue" | "setfloatvalue" | "setstringvalue" | "setformvalue" => arg(2),
                _ => Value::Unknown,
            });
        }
        let found = self
            .look(class, "", function)
            .filter(|(_, found)| !found.native);
        if let Some((class, found)) = found {
            return self.run(None, &class, &found, args);
        }
        if args.iter().any(Value::is_unknown) {
            return Ok(Value::Unknown);
        }
        Ok(match (class, function) {
            ("math", _) => {
                let (a, b) = (arg(0).float(), arg(1).float());
                match function {
                    "abs" => Value::Float(a.abs()),
                    "ceiling" => Value::Int(a.ceil() as i32),
                    "floor" => Value::Int(a.floor() as i32),
                    "pow" => Value::Float(a.powf(b)),
                    "sqrt" => Value::Float(a.sqrt()),
                    "logicaland" => Value::Int(arg(0).int() & arg(1).int()),
                    "logicalor" => Value::Int(arg(0).int() | arg(1).int()),
                    "leftshift" => Value::Int(arg(0).int().wrapping_shl(arg(1).int() as u32)),
                    "rightshift" => Value::Int(arg(0).int().wrapping_shr(arg(1).int() as u32)),
                    _ => Value::Unknown,
                }
            }
            ("stringutil", _) => string(function, &args),
            ("utility", _) => match function {
                "createintarray" | "createfloatarray" | "createboolarray" | "createstringarray"
                | "createformarray" => {
                    Value::array(vec![arg(1); arg(0).int().clamp(0, 1024) as usize])
                }
                "resizeintarray" | "resizefloatarray" | "resizeboolarray" | "resizestringarray"
                | "resizeformarray" => match arg(0) {
                    Value::Array(all) => {
                        let mut all = all.borrow().clone();
                        all.resize(arg(1).int().clamp(0, 1024) as usize, arg(2));
                        Value::array(all)
                    }
                    _ => Value::Unknown,
                },
                "wait" | "waitmenumode" | "waitgametime" => Value::None,
                "isinmenumode" => Value::Bool(true),
                _ => Value::Unknown,
            },
            ("game", "getmodbyname") => {
                let place = self.world.plugin(&arg(0).text());
                Value::Int(place.map_or(255, |place| place.min(254) as i32))
            }
            ("game", "isplugininstalled") => {
                Value::Bool(self.world.plugin(&arg(0).text()).is_some())
            }
            ("game", "getformfromfile") => match self.world.plugin(&arg(1).text()) {
                Some(_) => Value::Form((name(&arg(1).text()), arg(0).int() as u32 & 0xff_ffff)),
                None => Value::None,
            },
            ("input", "getmappedkey") => match self.world.key(&arg(0).text()) {
                Some(key) if arg(1).int() == 255 || arg(1).int() == 0 => Value::Int(key as i32),
                _ => Value::Unknown,
            },
            ("quest", "getquest") => self
                .world
                .quest(&arg(0).text())
                .map_or(Value::None, Value::Form),
            ("skse", "getversion" | "getversionminor") => Value::Int(2),
            ("skse", "getversionbeta") => Value::Int(6),
            ("skse", "getversionrelease" | "getscriptversionrelease") => Value::Int(73),
            _ => Value::Unknown,
        })
    }

    /// What the scripts of SkyUI and the game do.
    fn base(&mut self, me: &Rc<Object>, function: &str, args: Vec<Value>) -> Done<Value> {
        let arg = |at: usize| args.get(at).cloned().unwrap_or(Value::None);
        let set = |name: &str, value: Value| {
            me.variables.borrow_mut().insert(name.into(), value);
        };
        match function {
            "gotostate" => {
                let new = name(&arg(0).text());
                self.call(me, "onendstate", Vec::new())?;
                me.state.replace(new);
                return self.call(me, "onbeginstate", Vec::new());
            }
            "getstate" => return Ok(Value::Text(me.state.borrow().clone())),
            "getowningquest" => {
                let quest = me.form.as_ref().map(quest_of);
                return Ok(quest.map_or(Value::None, Value::Form));
            }
            "getalias" | "getaliasbyname" | "getnthalias" => {
                let quest = me.form.clone().map_or(Value::Unknown, Value::Form);
                return self.method(&quest, function, args);
            }
            "getvalue" | "getvalueint" | "setvalue" | "setvalueint" => {
                let form = me.form.clone().map_or(Value::Unknown, Value::Form);
                return self.method(&form, function, args);
            }
            _ => (),
        }
        let is_quiet = ["on", "register", "unregister", "send", "add_", "set"];
        if !self.is_menu(&me.class) {
            // Events that nobody listens to, and what only the game would do.
            let is_quiet = is_quiet.iter().any(|start| function.starts_with(start));
            return Ok(if is_quiet {
                Value::None
            } else {
                Value::Unknown
            });
        }
        let flags = |at: usize| arg(at).int();
        let kind = |of: &str| {
            Some(match of {
                "header" => Kind::Header,
                "text" => Kind::Text,
                "toggle" => Kind::Toggle,
                "slider" => Kind::Slider,
                "menu" => Kind::Menu,
                "color" => Kind::Color,
                "keymap" => Kind::Key,
                "input" => Kind::Input,
                _ => return None,
            })
        };
        // `AddToggleOption(text, on, flags)`, and `AddToggleOptionST(state, text, on, flags)`.
        if let Some(rest) = function.strip_prefix("add") {
            let (rest, by_state) = match rest.strip_suffix("st") {
                Some(rest) => (rest, true),
                None => (rest, false),
            };
            if rest == "emptyoption" {
                return Ok(self.add(None));
            }
            if let Some(kind) = rest.strip_suffix("option").and_then(kind) {
                let first = usize::from(by_state);
                let state = if by_state {
                    name(&arg(0).text())
                } else {
                    "".into()
                };
                let is_text = matches!(kind, Kind::Text | Kind::Menu | Kind::Input);
                let (shown, number, last) = match kind {
                    Kind::Header => ("".into(), Value::Int(0), 1),
                    _ if is_text => (arg(first + 1), Value::Int(0), 2),
                    Kind::Slider => (arg(first + 2), arg(first + 1), 3),
                    _ => ("".into(), arg(first + 1), 2),
                };
                let taken = by_state && self.lines.iter().flatten().any(|line| line.state == state);
                if taken {
                    return Ok(Value::None);
                }
                return Ok(self.add(Some(Line {
                    kind,
                    text: arg(first),
                    shown,
                    number,
                    flags: flags(first + last),
                    state,
                    after: None,
                })));
            }
        }
        match function {
            "oninit" => return self.call(me, "ongamereload", Vec::new()),
            "ongamereload" => {
                if !me.variables.borrow().contains_key("_initialized") {
                    set("_initialized", Value::Bool(true));
                    self.call(me, "onconfiginit", Vec::new())?;
                }
                let version = self.call(me, "getversion", Vec::new())?;
                let me_value = Value::Object(me.clone());
                let old = self.property(&me_value, "currentversion")?;
                if old.int() < version.int() {
                    self.call(me, "onversionupdatebase", vec![version.clone()])?;
                    self.call(me, "onversionupdate", vec![version.clone()])?;
                    self.set_property(&me_value, "currentversion", version)?;
                }
            }
            "getversion" => return Ok(Value::Int(1)),
            "setcursorposition" if (0..LINES as i32).contains(&arg(0).int()) => {
                self.cursor = arg(0).int();
            }
            "setcursorfillmode" if matches!(arg(0).int(), 1 | 2) => self.fill = arg(0).int(),
            "setinfotext" => self.info = arg(0),
            "setsliderdialogstartvalue" => self.asked.slider[0] = Some(arg(0)),
            "setsliderdialogdefaultvalue" => self.asked.slider[1] = Some(arg(0)),
            "setsliderdialogrange" => {
                self.asked.slider[2] = Some(arg(0));
                self.asked.slider[3] = Some(arg(1));
            }
            "setsliderdialoginterval" => self.asked.slider[4] = Some(arg(0)),
            "setmenudialogoptions" => {
                if let Value::Array(all) = arg(0) {
                    self.asked.entries = all.borrow().clone();
                }
            }
            "setmenudialogdefaultindex" | "setcolordialogdefaultcolor" => {
                self.asked.preset = Some(arg(0));
            }
            // Nobody is there who could say yes.
            "showmessage" => {
                self.is_asking = true;
                return Ok(Value::Bool(false));
            }
            "settextoptionvalue" => {
                let at = usize::try_from(arg(0).int() - self.page * 256).ok();
                if let Some(Some(line)) = at.and_then(|at| self.lines.get_mut(at)) {
                    line.shown = arg(1);
                }
            }
            "settextoptionvaluest" => {
                let own = name(&arg(2).text());
                let state = if own.is_empty() {
                    me.state.borrow().clone()
                } else {
                    own
                };
                let mut lines = self.lines.iter_mut().flatten();
                if let Some(line) = lines.find(|line| line.state == state) {
                    line.shown = arg(0);
                }
            }
            "forcepagereset" => self.is_old = true,
            _ if is_quiet.iter().any(|start| function.starts_with(start)) => (),
            "loadcustomcontent" | "unloadcustomcontent" => (),
            _ => return Ok(Value::Unknown),
        }
        Ok(Value::None)
    }

    /// The number of the new line, or -1 if the page is full.
    fn add(&mut self, mut line: Option<Line>) -> Value {
        let Ok(at) = usize::try_from(self.cursor) else {
            return Value::Int(-1);
        };
        if let Some(line) = &mut line {
            line.after = match self.fill {
                1 => (at % 2 == 1).then(|| at - 1),
                _ => at.checked_sub(2),
            };
        }
        self.lines[at] = line;
        self.cursor += self.fill;
        if self.cursor >= LINES as i32 {
            self.cursor = -1;
        }
        Value::Int(at as i32 + self.page * 256)
    }

    /// Makes a page, as SkyUI does when somebody chooses it. The first one has no name and is -1.
    pub fn show(&mut self, menu: &Rc<Object>, page: &str, number: i32) -> Done<&[Option<Line>]> {
        self.page = number + 1;
        self.lines = vec![None; LINES];
        (self.cursor, self.fill) = (0, 1);
        self.open = page.into();
        let page = Value::Text(self.open.clone());
        menu.variables
            .borrow_mut()
            .insert(variable("currentpage"), page.clone());
        self.call(menu, "onpagereset", vec![page])?;
        Ok(&self.lines)
    }

    /// Calls the function of the menu for one line of the open page.
    fn ask(&mut self, menu: &Rc<Object>, at: usize, by_state: &str, by_id: &str) -> Done<()> {
        let state = self.lines[at].as_ref().map(|line| line.state.clone());
        match state.filter(|state| !state.is_empty()) {
            Some(state) => {
                let old = menu.state.replace(state);
                let done = self.call(menu, by_state, Vec::new());
                menu.state.replace(old);
                done?;
            }
            None => {
                let id = Value::Int(at as i32 + self.page * 256);
                self.call(menu, by_id, vec![id])?;
            }
        }
        Ok(())
    }

    /// The text at the bottom for this line.
    pub fn help(&mut self, menu: &Rc<Object>, at: usize) -> Done<Value> {
        self.info = Value::None;
        self.ask(menu, at, "onhighlightst", "onoptionhighlight")?;
        Ok(std::mem::replace(&mut self.info, Value::None))
    }

    /// Opens the small window of a slider, a list or a colour.
    pub fn open(&mut self, menu: &Rc<Object>, at: usize, kind: Kind) -> Done<Asked> {
        self.asked = Asked::default();
        let (by_state, by_id) = match kind {
            Kind::Slider => ("onslideropenst", "onoptionslideropen"),
            Kind::Menu => ("onmenuopenst", "onoptionmenuopen"),
            _ => ("oncoloropenst", "onoptioncoloropen"),
        };
        self.ask(menu, at, by_state, by_id)?;
        Ok(std::mem::take(&mut self.asked))
    }

    /// Presses a text. `None` if the menu asks something then. Else the page can have other lines now.
    pub fn press(&mut self, menu: &Rc<Object>, at: usize) -> Done<Option<&Line>> {
        (self.is_asking, self.is_old) = (false, false);
        self.ask(menu, at, "onselectst", "onoptionselect")?;
        if self.is_asking {
            return Ok(None);
        }
        if self.is_old {
            let (page, number) = (self.open.clone(), self.page - 1);
            self.show(menu, &page, number)?;
        }
        Ok(self.lines[at].as_ref())
    }

    pub fn lines(&self) -> &[Option<Line>] {
        &self.lines
    }

    pub fn variable(&mut self, menu: &Rc<Object>, name: &str) -> Done<Value> {
        self.property(&Value::Object(menu.clone()), name)
    }

    /// After it was stopped in the middle, the next call starts anew.
    pub fn rest(&mut self) {
        self.depth = 0;
        self.done += STEPS - self.steps;
        self.steps = STEPS;
    }
}

/// Where a property has its value. The scripts of a menu also use those of SkyUI by this name.
fn variable(property: &str) -> Name {
    format!("::{property}_var").into()
}

/// The scripts of the game itself only have a base there, and no menu is one of them.
fn is_of_game(script: &Script) -> bool {
    matches!(
        &*script.name,
        "form"
            | "quest"
            | "globalvariable"
            | "actor"
            | "objectreference"
            | "alias"
            | "formlist"
            | "referencealias"
            | "spell"
            | "perk"
            | "faction"
            | "keyword"
            | "magiceffect"
            | "message"
    )
}

fn jump(arg: &Arg) -> i32 {
    match arg {
        Arg::Int(by) => *by,
        _ => 1,
    }
}

/// Nobody knows what comes out if one of them is unknown.
fn known<const N: usize>(values: [Value; N], make: impl FnOnce([Value; N]) -> Value) -> Value {
    if values.iter().any(Value::is_unknown) {
        return Value::Unknown;
    }
    make(values)
}

fn calculated(op: Op, a: &Value, b: &Value) -> Value {
    let (x, y) = (a.int(), b.int());
    let (f, g) = (a.float(), b.float());
    match op {
        Op::AddInt => Value::Int(x.wrapping_add(y)),
        Op::SubInt => Value::Int(x.wrapping_sub(y)),
        Op::MulInt => Value::Int(x.wrapping_mul(y)),
        Op::DivInt => Value::Int(x.checked_div(y).unwrap_or(0)),
        Op::Mod => Value::Int(x.checked_rem(y).unwrap_or(0)),
        Op::AddFloat => Value::Float(f + g),
        Op::SubFloat => Value::Float(f - g),
        Op::MulFloat => Value::Float(f * g),
        Op::DivFloat => Value::Float(if g == 0.0 { 0.0 } else { f / g }),
        Op::Equal => Value::Bool(a.is_same(b)),
        Op::Less => Value::Bool(f < g),
        Op::LessEqual => Value::Bool(f <= g),
        Op::Greater => Value::Bool(f > g),
        Op::GreaterEqual => Value::Bool(f >= g),
        _ => Value::Unknown,
    }
}

/// The functions of SKSE for texts.
fn string(function: &str, args: &[Value]) -> Value {
    let text = |at: usize| args.get(at).map_or_else(|| "".into(), Value::text);
    let number = |at: usize| args.get(at).map_or(0, Value::int);
    let all: Vec<char> = text(0).chars().collect();
    match function {
        "getlength" => Value::Int(all.len() as i32),
        "getnthchar" => {
            let one = usize::try_from(number(1)).ok().and_then(|at| all.get(at));
            Value::Text(one.map(char::to_string).unwrap_or_default().into())
        }
        "substring" => {
            let rest = all.iter().skip(number(1).max(0) as usize);
            let length = if number(2) > 0 {
                number(2) as usize
            } else {
                usize::MAX
            };
            Value::Text(rest.take(length).collect::<String>().into())
        }
        "find" => {
            let (whole, part) = (text(0).to_lowercase(), text(1).to_lowercase());
            let start = number(2).max(0) as usize;
            let found = whole.get(start..).and_then(|rest| rest.find(&*part));
            Value::Int(found.map_or(-1, |at| (at + start) as i32))
        }
        "split" => {
            let (whole, by) = (text(0), text(1));
            Value::array(whole.split(&*by).map(Value::from).collect())
        }
        "asord" => Value::Int(all.first().map_or(0, |c| *c as i32)),
        "aschar" => {
            let one = u32::try_from(number(0)).ok().and_then(char::from_u32);
            Value::Text(one.map(|c| c.to_string()).unwrap_or_default().into())
        }
        _ => Value::Unknown,
    }
}

struct Frame<'a> {
    me: Option<&'a Rc<Object>>,
    function: &'a Function,
    locals: Vec<Value>,
    /// The script that the function is from. The parent of a call is that of this one.
    class: &'a str,
}

impl Frame<'_> {
    fn get(&self, arg: &Arg) -> Value {
        match arg {
            Arg::None => Value::None,
            Arg::Int(number) => Value::Int(*number),
            Arg::Float(number) => Value::Float(*number),
            Arg::Bool(on) => Value::Bool(*on),
            Arg::Text(text) => Value::Text(text.clone()),
            Arg::Local(at) => self.locals[*at].clone(),
            Arg::Name(name) => match self.me {
                Some(me) if &**name == "self" => Value::Object(me.clone()),
                Some(me) if &**name == "::state" => Value::Text(me.state.borrow().clone()),
                Some(me) => me
                    .variables
                    .borrow()
                    .get(name)
                    .cloned()
                    .unwrap_or(Value::None),
                None => Value::None,
            },
        }
    }

    fn set(&mut self, arg: &Arg, value: Value) {
        match arg {
            Arg::Local(at) => self.locals[*at] = value,
            Arg::Name(name) => {
                if let Some(me) = self.me.filter(|_| &**name != "::nonevar") {
                    me.variables.borrow_mut().insert(name.clone(), value);
                }
            }
            _ => (),
        }
    }

    /// The type of a variable.
    fn kind(&self, arg: &Arg) -> Name {
        match arg {
            Arg::Local(at) => self.function.locals[*at].1.clone(),
            Arg::Name(name) => self
                .me
                .and_then(|me| me.kinds.get(name).cloned())
                .unwrap_or_else(|| "".into()),
            _ => "".into(),
        }
    }

    fn name(&self, arg: &Arg) -> Name {
        match arg {
            Arg::Name(name) => name.clone(),
            // A local with the same name as a function.
            Arg::Local(at) => self.function.locals[*at].0.clone(),
            Arg::Text(text) => name(text),
            _ => "".into(),
        }
    }
}
