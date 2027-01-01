//! Battle log in Showdown's protocol, split per viewer like Showdown does.

use std::fmt::{self, Write};
use std::ops::Range;

use arrayvec::ArrayString;

use super::{Battle, MonRef};
use crate::dex::types::SpeciesId;

/// A log entry on its own (the banner's). `Split` lines differ by viewer: the
/// owning side sees `secret` (exact HP), everyone else sees `shared`
/// (percentage HP). A battle's own lines are in a [`Log`].
#[derive(Clone, Debug)]
pub enum LogEntry {
    Plain(String),
    Split {
        side: usize,
        secret: String,
        shared: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    Side(usize),
    Spectator,
    Omniscient,
}

impl LogEntry {
    pub fn render(&self, viewer: Viewer) -> &str {
        match self {
            LogEntry::Plain(s) => s,
            LogEntry::Split {
                side,
                secret,
                shared,
            } => match viewer {
                Viewer::Side(v) if v == *side => secret,
                Viewer::Omniscient => secret,
                _ => shared,
            },
        }
    }
}

/// One line of a [`Log`]: where its text is.
#[derive(Clone, Copy, Debug)]
struct Line {
    start: u32,
    /// Where the owner's text ends and everyone else's starts (`end` for a
    /// line that is the same for all).
    split: u32,
    end: u32,
    /// The owning side of a split line.
    side: Option<u8>,
}

/// A battle's lines, one text after the other: adding a line allocates
/// nothing once the buffers have grown.
#[derive(Clone, Debug, Default)]
pub struct Log {
    text: String,
    lines: Vec<Line>,
}

impl Log {
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.lines.clear();
    }

    /// Line `i` as `viewer` sees it.
    pub fn line(&self, i: usize, viewer: Viewer) -> &str {
        self.text_of(self.lines[i], viewer)
    }

    /// The lines of `range` as `viewer` sees them.
    pub fn lines(&self, range: Range<usize>, viewer: Viewer) -> impl Iterator<Item = &str> {
        self.lines[range]
            .iter()
            .map(move |&l| self.text_of(l, viewer))
    }

    fn text_of(&self, l: Line, viewer: Viewer) -> &str {
        let (from, to) = match (l.side, viewer) {
            (None, _) | (Some(_), Viewer::Omniscient) => (l.start, l.split),
            (Some(side), Viewer::Side(v)) if v == side as usize => (l.start, l.split),
            _ => (l.split, l.end),
        };
        &self.text[from as usize..to as usize]
    }

    fn push(&mut self, line: &str) {
        let start = self.text.len() as u32;
        self.text.push_str(line);
        let end = self.text.len() as u32;
        self.lines.push(Line {
            start,
            split: end,
            end,
            side: None,
        });
    }

    fn write(&mut self, text: fmt::Arguments<'_>) {
        self.text
            .write_fmt(text)
            .expect("writing to a string does not fail");
    }

    /// A line that is the same for everyone; `None` past the end or for one
    /// that is not.
    pub(crate) fn plain(&self, i: usize) -> Option<&str> {
        let l = self.lines.get(i).filter(|l| l.side.is_none())?;
        Some(self.text_of(*l, Viewer::Omniscient))
    }

    /// Replace the text of line `i`, one that is the same for everyone.
    pub(crate) fn set_plain(&mut self, i: usize, text: &str) {
        let start = self.text.len() as u32;
        self.text.push_str(text);
        let end = self.text.len() as u32;
        self.lines[i] = Line {
            start,
            split: end,
            end,
            side: None,
        };
    }

    pub(crate) fn remove(&mut self, i: usize) {
        self.lines.remove(i);
    }
}

/// A short text held inline (on the heap past `N` bytes): log lines and the
/// names in them are written without allocating.
#[derive(Clone, Debug)]
pub enum Inline<const N: usize> {
    Stack(ArrayString<N>),
    Heap(String),
}

/// A Pokémon's log identity ("p1a: Name").
pub type Ident = Inline<46>;
/// A log line being written (`log_line!`).
pub(crate) type LineText = Inline<190>;

impl<const N: usize> Inline<N> {
    #[inline]
    pub(crate) fn new(text: fmt::Arguments<'_>) -> Inline<N> {
        let mut stack = ArrayString::new();
        match stack.write_fmt(text) {
            Ok(()) => Inline::Stack(stack),
            Err(_) => Inline::Heap(text.to_string()),
        }
    }
}

impl<const N: usize> Default for Inline<N> {
    fn default() -> Inline<N> {
        Inline::Stack(ArrayString::new())
    }
}

impl<const N: usize> From<&str> for Inline<N> {
    fn from(text: &str) -> Inline<N> {
        match ArrayString::from(text) {
            Ok(stack) => Inline::Stack(stack),
            Err(_) => Inline::Heap(text.to_string()),
        }
    }
}

impl<const N: usize> std::ops::Deref for Inline<N> {
    type Target = str;
    #[inline]
    fn deref(&self) -> &str {
        match self {
            Inline::Stack(s) => s,
            Inline::Heap(s) => s,
        }
    }
}

impl<const N: usize> AsRef<str> for Inline<N> {
    fn as_ref(&self) -> &str {
        self
    }
}

impl<const N: usize> fmt::Display for Inline<N> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

/// HP as Showdown reports it to the owner: "hp/maxhp" plus status.
pub fn secret_health(hp: u16, maxhp: u16, status: &'static str) -> String {
    Secret(hp, maxhp, status).to_string()
}

/// HP as Champions shows it to others (Showdown `getHealth`, champions branch):
/// floor percentage (at least 1), with a colour flag at 20% and 50%.
pub fn shared_health(hp: u16, maxhp: u16, status: &'static str) -> String {
    Shared(hp, maxhp, status).to_string()
}

/// "hp/maxhp" and the status as the owner sees them ([`secret_health`]), written.
struct Secret(u16, u16, &'static str);
/// As everyone else sees them ([`shared_health`]), written.
struct Shared(u16, u16, &'static str);

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let &Secret(hp, maxhp, status) = self;
        if hp == 0 {
            return f.write_str("0 fnt");
        }
        write!(f, "{hp}/{maxhp}")?;
        write_status(f, status)
    }
}

impl fmt::Display for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let &Shared(hp, maxhp, status) = self;
        if hp == 0 {
            return f.write_str("0 fnt");
        }
        let (hp, maxhp) = (hp as u32, maxhp as u32);
        let pct = (100 * hp / maxhp).max(1);
        write!(f, "{pct}/100")?;
        match pct {
            20 => f.write_str(if hp * 5 > maxhp { "y" } else { "r" })?,
            50 => f.write_str(if hp * 2 > maxhp { "g" } else { "y" })?,
            _ => {}
        }
        write_status(f, status)
    }
}

fn write_status(f: &mut fmt::Formatter<'_>, status: &str) -> fmt::Result {
    if status.is_empty() {
        return Ok(());
    }
    f.write_str(" ")?;
    f.write_str(status)
}

impl Battle {
    /// Appends a log line; with logging off, nothing (a `&str` line is not
    /// even copied).
    pub fn add(&mut self, line: impl AsRef<str>) {
        if self.log_enabled {
            self.log.push(line.as_ref());
        }
    }

    /// Log lines for a viewer, from index `from`.
    pub fn log_lines(&self, viewer: Viewer, from: usize) -> Vec<String> {
        let n = self.log.len();
        self.log
            .lines(from.min(n)..n, viewer)
            .map(str::to_string)
            .collect()
    }

    /// A Pokémon's log identity ("p1a: Name"); empty when logging is off,
    /// since only log lines use it.
    #[inline(always)]
    pub fn ident(&self, r: MonRef) -> Ident {
        if !self.log_enabled {
            return Ident::default();
        }
        self.format_ident(r)
    }

    #[inline(never)]
    fn format_ident(&self, (s, i): MonRef) -> Ident {
        let m = &self.sides[s].mons[i];
        // Illusion names the Pokémon after its disguise.
        let name = m.illusion.as_deref().unwrap_or(&m.name);
        // A fainted Pokémon is no longer active (Showdown clears `isActive`
        // right after its faint line), so it is named without a slot.
        let slot = if m.is_active && !m.fainted && !m.revived {
            ["a", "b", "c"][m.position]
        } else {
            ""
        };
        Ident::new(format_args!("{}{slot}: {name}", self.sides[s].id()))
    }

    pub fn details(&self, s: usize, i: usize) -> String {
        let species = self.details_species(self.sides[s].mons[i].base_species);
        let mut d = String::with_capacity(species.len() + 16);
        self.write_details(s, i, &mut d);
        d
    }

    /// The species name `getUpdatedDetails` shows: Greninja-Bond and Rockruff-Dusk show as their
    /// base species (hard-coded in Showdown's `pokemon.ts`).
    pub(crate) fn details_species(&self, id: SpeciesId) -> &str {
        let sp = self.dex.species(id);
        if matches!(sp.name.as_str(), "Greninja-Bond" | "Rockruff-Dusk") {
            &sp.base_species
        } else {
            &sp.name
        }
    }

    /// `details` appended to `d`.
    pub(crate) fn write_details(&self, s: usize, i: usize, d: &mut String) {
        let m = &self.sides[s].mons[i];
        let species = self.details_species(m.base_species);
        d.push_str(species);
        if m.level != 100 {
            d.push_str(", L");
            // The level's decimal digits (a u8), without the formatter.
            let l = m.level;
            if l >= 100 {
                d.push((b'0' + l / 100) as char);
            }
            if l >= 10 {
                d.push((b'0' + l / 10 % 10) as char);
            }
            d.push((b'0' + l % 10) as char);
        }
        if m.gender == "M" || m.gender == "F" {
            d.push_str(", ");
            d.push_str(&m.gender);
        }
        if m.shiny {
            d.push_str(", shiny");
        }
    }

    /// Add a line whose last field is the Pokémon's health, split per viewer.
    pub(crate) fn add_health(&mut self, prefix: fmt::Arguments<'_>, who: MonRef, suffix: &str) {
        if !self.log_enabled {
            return;
        }
        let m = &self.sides[who.0].mons[who.1];
        let (hp, maxhp, status) = (m.hp, m.maxhp, m.status.id());
        let log = &mut self.log;
        let start = log.text.len();
        log.write(prefix);
        log.text.push('|');
        let health = log.text.len();
        log.write(format_args!("{}{suffix}", Secret(hp, maxhp, status)));
        let split = log.text.len();
        log.text.extend_from_within(start..health);
        log.write(format_args!("{}{suffix}", Shared(hp, maxhp, status)));
        log.lines.push(Line {
            start: start as u32,
            split: split as u32,
            end: log.text.len() as u32,
            side: Some(who.0 as u8),
        });
    }
}
