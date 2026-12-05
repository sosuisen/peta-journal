//! The events the driver gives the devices and the shared folder, and how they are written:
//! a failing run prints its events one a line, and `parse` reads such lines back.

use std::fmt;

/// An item the changes are about: x, y and z of the page a, w of the page b, and the item
/// that the change `add <page> <n>` made
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    X,
    Y,
    Z,
    W,
    New(u8),
}

/// A page: a and b of the directory `d/`, which all devices hold from the start, and the
/// page `p<n>` that the change `newpage <n>` made
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pg {
    A,
    B,
    New(u8),
}

/// One change a user makes on a device
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Change {
    Body(Item),
    Add(Pg, u8),
    Delete(Item),
    MoveFirst(Item),
    MoveLast(Item),
    MoveTo(Item, Pg),
    Rename(Pg),
    /// To the directory `e/`
    MovePage(Pg),
    DeletePage(Pg),
    NewPage(u8),
    Tag(Pg),
    Property(Pg, &'static str),
    Define(&'static str, bool),
    Undefine(&'static str),
}

/// The keys of the properties and definitions the changes use
pub const KEYS: [&str; 5] = ["note", "memo", "level_n", "score_n", "rank_n"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Act {
    /// The user makes a change
    User(Change),
    /// The user answers "delete" to the question about the file of a page that went, for
    /// the pages a user deleted
    Answer,
    /// The device writes the pages that wait in its queue
    Export,
    /// The device scans its folder
    Scan,
    /// The device takes in one file, as the watcher of the server does
    Take(String),
    /// The device is started again on its database and folder
    Restart,
    /// The clock of the device jumps ahead by the milliseconds, or back
    Clock(i64),
    /// The file gets a new time and keeps its content, as a tool that copies the folder
    /// back or writes the same again does
    Touch(String),
    /// The cloud takes what changed in the folder of the device
    Up,
    /// The device writes the pages that wait, and the cloud takes them at once: `export`
    /// and `up` as one step, for the scenarios that put every order
    Write,
    /// The cloud puts the latest version of one file into the folder of the device
    Down(String),
}

/// An act and the device it is of
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Event {
    pub device: usize,
    pub act: Act,
}

pub fn on(device: usize, act: Act) -> Event {
    Event { device, act }
}

pub fn user(device: usize, change: Change) -> Event {
    on(device, Act::User(change))
}

fn lower<T: fmt::Debug>(value: T) -> String {
    format!("{value:?}").to_lowercase().replace(['(', ')'], "")
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Change::*;
        match self {
            Body(i) => write!(f, "body {}", lower(i)),
            Add(p, n) => write!(f, "add {} {n}", lower(p)),
            Delete(i) => write!(f, "delete {}", lower(i)),
            MoveFirst(i) => write!(f, "first {}", lower(i)),
            MoveLast(i) => write!(f, "last {}", lower(i)),
            MoveTo(i, p) => write!(f, "moveto {} {}", lower(i), lower(p)),
            Rename(p) => write!(f, "rename {}", lower(p)),
            MovePage(p) => write!(f, "movepage {}", lower(p)),
            DeletePage(p) => write!(f, "deletepage {}", lower(p)),
            NewPage(n) => write!(f, "newpage {n}"),
            Tag(p) => write!(f, "tag {}", lower(p)),
            Property(p, key) => write!(f, "prop {} {key}", lower(p)),
            Define(key, page) => write!(f, "define {key} {}", if *page { "page" } else { "item" }),
            Undefine(key) => write!(f, "undefine {key}"),
        }
    }
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "d{} ", self.device)?;
        match &self.act {
            Act::User(change) => write!(f, "{change}"),
            Act::Answer => write!(f, "answer"),
            Act::Export => write!(f, "export"),
            Act::Scan => write!(f, "scan"),
            Act::Take(path) => write!(f, "take {path}"),
            Act::Restart => write!(f, "restart"),
            Act::Clock(millis) => write!(f, "clock {millis}"),
            Act::Touch(path) => write!(f, "touch {path}"),
            Act::Up => write!(f, "up"),
            Act::Write => write!(f, "write"),
            Act::Down(path) => write!(f, "down {path}"),
        }
    }
}

fn item(word: &str) -> Item {
    match word {
        "x" => Item::X,
        "y" => Item::Y,
        "z" => Item::Z,
        "w" => Item::W,
        new => Item::New(new.strip_prefix("new").unwrap().parse().unwrap()),
    }
}

fn page(word: &str) -> Pg {
    match word {
        "a" => Pg::A,
        "b" => Pg::B,
        new => Pg::New(new.strip_prefix("new").unwrap().parse().unwrap()),
    }
}

fn key(word: &str) -> &'static str {
    KEYS.iter().find(|k| **k == word).unwrap()
}

/// Reads the events of a run back, one a line or with `;` between them
pub fn parse(text: &str) -> Vec<Event> {
    let lines = text.split([';', '\n']).map(str::trim);
    lines.filter(|l| !l.is_empty()).map(parse_one).collect()
}

fn parse_one(line: &str) -> Event {
    let (device, rest) = line.split_once(' ').unwrap();
    let device = device.strip_prefix('d').unwrap().parse().unwrap();
    let (word, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    let words: Vec<&str> = rest.split(' ').collect();
    use Change::*;
    let act = match word {
        "answer" => Act::Answer,
        "export" => Act::Export,
        "scan" => Act::Scan,
        "take" => Act::Take(rest.to_string()),
        "restart" => Act::Restart,
        "clock" => Act::Clock(rest.parse().unwrap()),
        "touch" => Act::Touch(rest.to_string()),
        "up" => Act::Up,
        "write" => Act::Write,
        "down" => Act::Down(rest.to_string()),
        "body" => Act::User(Body(item(rest))),
        "add" => Act::User(Add(page(words[0]), words[1].parse().unwrap())),
        "delete" => Act::User(Delete(item(rest))),
        "first" => Act::User(MoveFirst(item(rest))),
        "last" => Act::User(MoveLast(item(rest))),
        "moveto" => Act::User(MoveTo(item(words[0]), page(words[1]))),
        "rename" => Act::User(Rename(page(rest))),
        "movepage" => Act::User(MovePage(page(rest))),
        "deletepage" => Act::User(DeletePage(page(rest))),
        "newpage" => Act::User(NewPage(rest.parse().unwrap())),
        "tag" => Act::User(Tag(page(rest))),
        "prop" => Act::User(Property(page(words[0]), key(words[1]))),
        "define" => Act::User(Define(key(words[0]), words[1] == "page")),
        "undefine" => Act::User(Undefine(key(rest))),
        other => panic!("no such event: {other}"),
    };
    on(device, act)
}

pub fn print(events: &[Event]) -> String {
    let lines: Vec<String> = events.iter().map(Event::to_string).collect();
    lines.join("\n")
}
