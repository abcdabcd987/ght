//! Untrusted log styling, not a terminal emulator. Only typed SGR survives.
//! vte's default `no_std` feature bounds its ignored OSC buffer.
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use vte::{Params, Parser, Perform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color {
    Indexed(u8),
    Rgb(u8, u8, u8),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Style {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub start: usize,
    pub end: usize,
    pub style: Style,
}
fn color(fields: &[u16]) -> Option<Color> {
    match fields {
        [5, n] => Some(Color::Indexed((*n).try_into().ok()?)),
        [2, r, g, b] | [2, 0, r, g, b] => Some(Color::Rgb(
            (*r).try_into().ok()?,
            (*g).try_into().ok()?,
            (*b).try_into().ok()?,
        )),
        _ => None,
    }
}
impl Style {
    fn apply(&mut self, params: &Params) {
        let mut fields = params.iter();
        while let Some(field) = fields.next() {
            let code = field[0];
            if matches!(code, 38 | 48 | 58) {
                // Consume a color tuple atomically. An invalid RGB channel must
                // never be reinterpreted as (for example) a reset or bold code.
                let value = if field.len() > 1 {
                    color(&field[1..])
                } else if let Some(mode) = fields.next().filter(|p| p.len() == 1) {
                    let count = match mode[0] {
                        5 => 1,
                        2 => 3,
                        _ => return,
                    };
                    let mut tuple = vec![mode[0]];
                    for _ in 0..count {
                        let Some(part) = fields.next().filter(|p| p.len() == 1) else {
                            return;
                        };
                        tuple.push(part[0]);
                    }
                    color(&tuple)
                } else {
                    return;
                };
                if let Some(value) = value {
                    if code == 38 {
                        self.fg = Some(value);
                    } else if code == 48 {
                        self.bg = Some(value);
                    }
                }
                continue;
            }
            if field.len() != 1 {
                continue;
            }
            match code {
                0 => *self = Self::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                9 => self.strike = true,
                22 => {
                    self.bold = false;
                    self.dim = false;
                }
                23 => self.italic = false,
                24 => self.underline = false,
                29 => self.strike = false,
                30..=37 => self.fg = Some(Color::Indexed((code - 30) as u8)),
                39 => self.fg = None,
                40..=47 => self.bg = Some(Color::Indexed((code - 40) as u8)),
                49 => self.bg = None,
                90..=97 => self.fg = Some(Color::Indexed((code - 90 + 8) as u8)),
                100..=107 => self.bg = Some(Color::Indexed((code - 100 + 8) as u8)),
                _ => {} // No blink, conceal, hyperlinks, or terminal effects.
            }
        }
    }
    fn canonical(self) -> String {
        let mut codes = vec!["0".to_owned()];
        for (enabled, code) in [
            (self.bold, 1),
            (self.dim, 2),
            (self.italic, 3),
            (self.underline, 4),
            (self.strike, 9),
        ] {
            if enabled {
                codes.push(code.to_string());
            }
        }
        for (value, prefix) in [(self.fg, 38), (self.bg, 48)] {
            match value {
                Some(Color::Indexed(n)) => codes.push(format!("{prefix};5;{n}")),
                Some(Color::Rgb(r, g, b)) => codes.push(format!("{prefix};2;{r};{g};{b}")),
                None => {}
            }
        }
        format!("\x1b[{}m", codes.join(";"))
    }
}

#[derive(Default)]
pub struct Text {
    pub text: String,
    pub runs: Vec<Run>,
    pub style: Style,
}
impl Text {
    pub fn parse(bytes: &[u8], style: Style) -> Self {
        let mut text = Self {
            style,
            ..Self::default()
        };
        Parser::<1024>::new().advance(&mut text, bytes);
        text
    }
    fn push(&mut self, c: char) {
        let start = self.text.len();
        self.text.push(c);
        if self.style != Style::default() {
            if let Some(last) = self.runs.last_mut()
                && last.end == start
                && last.style == self.style
            {
                last.end = self.text.len();
            } else {
                self.runs.push(Run {
                    start,
                    end: self.text.len(),
                    style: self.style,
                });
            }
        }
    }
}
impl Perform for Text {
    fn print(&mut self, c: char) {
        if !c.is_control() {
            self.push(c);
        }
    }
    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' => self.push('\n'),
            b'\t' => {
                for _ in 0..4 {
                    self.push(' ');
                }
            }
            _ => {}
        }
    }
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if !ignore && intermediates.is_empty() && action == 'm' {
            self.style.apply(params);
        }
    }
}
/// Clip typed ranges after removing timestamps/BOM/marker prefixes, in UTF-8
/// byte coordinates. Plain lines and their identities never contain controls.
pub fn slice(runs: &[Run], start: usize, end: usize) -> Vec<Run> {
    runs[runs.partition_point(|r| r.end <= start)..]
        .iter()
        .take_while(|r| r.start < end)
        .map(|r| Run {
            start: r.start.max(start) - start,
            end: r.end.min(end) - start,
            style: r.style,
        })
        .collect()
}

/// Private spool encoding: printable UTF-8/LF plus canonical safe SGR only.
/// Each physical line starts independently; giant lines have a full style
/// checkpoint at least every 4096 text bytes. Nothing here reaches a terminal.
pub struct Writer<W> {
    parser: Parser<1024>,
    sink: Sink<W>,
}
struct Sink<W> {
    out: W,
    bytes: Vec<u8>,
    style: Style,
    written: Style,
    distance: usize,
}
impl<W: Write> Writer<W> {
    pub fn new(out: W) -> Self {
        Self {
            parser: Parser::new(),
            sink: Sink {
                out,
                bytes: Vec::new(),
                style: Style::default(),
                written: Style::default(),
                distance: 0,
            },
        }
    }
}
impl<W: Write> Write for Writer<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for chunk in bytes.chunks(4096) {
            self.parser.advance(&mut self.sink, chunk);
            self.sink.out.write_all(&self.sink.bytes)?;
            self.sink.bytes.clear();
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.sink.out.flush()
    }
}
impl<W> Sink<W> {
    fn push(&mut self, c: char) {
        if self.style != self.written || self.distance >= 4096 {
            self.bytes
                .extend_from_slice(self.style.canonical().as_bytes());
            self.written = self.style;
            self.distance = 0;
        }
        let mut bytes = [0; 4];
        self.bytes
            .extend_from_slice(c.encode_utf8(&mut bytes).as_bytes());
        self.distance += c.len_utf8();
    }
}
impl<W> Perform for Sink<W> {
    fn print(&mut self, c: char) {
        if !c.is_control() {
            self.push(c);
        }
    }
    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' => {
                if self.written != Style::default() {
                    self.bytes.extend_from_slice(b"\x1b[0m");
                }
                self.bytes.push(b'\n');
                self.written = Style::default();
                self.distance = 0;
            }
            b'\t' => {
                for _ in 0..4 {
                    self.push(' ');
                }
            }
            _ => {}
        }
    }
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if !ignore && intermediates.is_empty() && action == 'm' {
            self.style.apply(params);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/ansi.rs"]
mod tests;
