//! A small outliner that does what the user means, at once and in order: the bodies the core
//! must show once everything arrived (property (a)). It knows no undo.

use super::world::Act;

pub struct Reference {
    /// The id of each item that was there at the start, and the body of every item.
    items: Vec<(Option<String>, String)>,
    edited: usize,
    /// In characters.
    cursor: usize,
    /// The user left every field (selected items): the keys go nowhere until a click.
    out: bool,
}

impl Reference {
    pub fn new(items: &[(&str, &str)], start: &str) -> Reference {
        let edited = items.iter().position(|(id, _)| *id == start).unwrap();
        Reference {
            items: items
                .iter()
                .map(|(id, body)| (Some(id.to_string()), body.to_string()))
                .collect(),
            edited,
            cursor: items[edited].1.chars().count(),
            out: false,
        }
    }

    /// The id of the item the user is in, when it was there at the start.
    pub fn edited_id(&self) -> Option<String> {
        if self.out {
            return None;
        }
        self.items[self.edited].0.clone()
    }

    pub fn bodies(&self) -> Vec<String> {
        self.items.iter().map(|(_, body)| body.clone()).collect()
    }

    pub fn act(&mut self, act: &Act) {
        let len = |items: &Vec<(Option<String>, String)>, n: usize| items[n].1.chars().count();
        if self.out && !matches!(act, Act::Click(_)) {
            self.on_selection(act);
            return;
        }
        match act {
            Act::ShiftUp => self.out = true,
            Act::Letter(letter) => {
                let body = &mut self.items[self.edited].1;
                let at = body
                    .char_indices()
                    .nth(self.cursor)
                    .map_or(body.len(), |(at, _)| at);
                body.insert(at, *letter);
                self.cursor += 1;
            }
            Act::Enter => {
                let body = &mut self.items[self.edited].1;
                let at = body
                    .char_indices()
                    .nth(self.cursor)
                    .map_or(body.len(), |(at, _)| at);
                let rest = body.split_off(at);
                self.items.insert(self.edited + 1, (None, rest));
                self.edited += 1;
                self.cursor = 0;
            }
            Act::BackspaceAtStart => {
                if self.cursor == 0 && self.edited > 0 {
                    let (_, body) = self.items.remove(self.edited);
                    self.edited -= 1;
                    self.cursor = len(&self.items, self.edited);
                    self.items[self.edited].1.push_str(&body);
                }
            }
            Act::Down => {
                if self.edited + 1 < self.items.len() {
                    self.edited += 1;
                    self.cursor = self.cursor.min(len(&self.items, self.edited));
                }
            }
            Act::Up => {
                if self.edited > 0 {
                    self.edited -= 1;
                    self.cursor = self.cursor.min(len(&self.items, self.edited));
                }
            }
            Act::ClickOutside => {}
            Act::Click(id) => {
                if let Some(n) = self
                    .items
                    .iter()
                    .position(|(i, _)| i.as_deref() == Some(id))
                {
                    self.edited = n;
                    self.cursor = len(&self.items, n);
                    self.out = false;
                }
            }
            Act::MoveDown => {
                if self.edited + 1 < self.items.len() {
                    self.items.swap(self.edited, self.edited + 1);
                    self.edited += 1;
                }
            }
            Act::Undo => unreachable!("a reference with undo is not made"),
            // Delete in a field is not modeled: the stand-in shell sends nothing
            Act::Delete => {}
        }
    }

    /// A key while the item left by Shift+Up is selected: a move or a delete changes the
    /// selected item, and the other keys go nowhere.
    fn on_selection(&mut self, act: &Act) {
        match act {
            Act::MoveDown if self.edited + 1 < self.items.len() => {
                self.items.swap(self.edited, self.edited + 1);
                self.edited += 1;
            }
            Act::Delete => {
                self.items.remove(self.edited);
                self.edited = self.edited.min(self.items.len().saturating_sub(1));
            }
            Act::Undo => unreachable!("a reference with undo is not made"),
            _ => {}
        }
    }
}
