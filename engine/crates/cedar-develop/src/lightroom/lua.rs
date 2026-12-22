//! El lector de tablas de Lua de Lightcraft (`crates/engine/src/preset_import.rs`, rev `8bafed2`), portado tal cual: es lo que
//! lleva un `.lrtemplate`, el formato antiguo de los presets de Lightroom. Nunca ejecuta Lua. Copyright (c) 2026 ArtCraft Team
//! and the LightCraft contributors, MIT o Apache-2.0 (`THIRD_PARTY.md`). Vive en un crate que CedarLabs no enlaza (§33).

/// A value of a Lua table literal (what `.lrtemplate` files contain).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Lua {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    /// Positional items and named fields, in file order.
    Table(Vec<Lua>, Vec<(String, Lua)>),
}

impl Lua {
    pub(super) fn get(&self, key: &str) -> Option<&Lua> {
        match self {
            Lua::Table(_, m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub(super) fn str(&self) -> Option<&str> {
        match self {
            Lua::Str(s) => Some(s),
            _ => None,
        }
    }
}

struct LuaParser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

impl LuaParser<'_> {
    fn err<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what} at byte {}", self.i))
    }
    fn skip_ws(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"--") {
                self.i += 2;
                if let Some(level) = self.long_bracket_level() {
                    // an unterminated long comment runs to the end (as in Lua): going on past its
                    // opening would search the rest of the file again for every such opening
                    if self.long_string(level).is_err() {
                        self.i = self.s.len();
                    }
                } else {
                    while self.i < self.s.len() && self.s[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                continue;
            }
            break;
        }
    }
    /// `[[` / `[==[` at the cursor: its level (number of `=`).
    fn long_bracket_level(&self) -> Option<usize> {
        let r = &self.s[self.i..];
        if r.first() != Some(&b'[') {
            return None;
        }
        let eq = r[1..].iter().take_while(|c| **c == b'=').count();
        (r.get(1 + eq) == Some(&b'[')).then_some(eq)
    }
    fn long_string(&mut self, level: usize) -> Result<String, String> {
        self.i += level + 2;
        let close = format!("]{}]", "=".repeat(level));
        let rest = &self.s[self.i..];
        let end = rest.windows(close.len()).position(|w| w == close.as_bytes()).ok_or("unterminated long string")?;
        let mut text = String::from_utf8_lossy(&rest[..end]).to_string();
        if text.starts_with('\n') {
            text.remove(0);
        }
        self.i += end + close.len();
        Ok(text)
    }
    fn string(&mut self) -> Result<String, String> {
        let q = self.s[self.i];
        self.i += 1;
        let mut out = Vec::new();
        while self.i < self.s.len() {
            let c = self.s[self.i];
            self.i += 1;
            match c {
                c if c == q => return Ok(String::from_utf8_lossy(&out).to_string()),
                b'\\' => {
                    let e = *self.s.get(self.i).ok_or("bad escape")?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'0'..=b'9' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.s.get(self.i) {
                                    Some(d @ b'0'..=b'9') => {
                                        v = v * 10 + (d - b'0') as u32;
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v.min(255) as u8);
                        }
                        b'\n' => out.push(b'\n'),
                        other => out.push(other),
                    }
                }
                c => out.push(c),
            }
        }
        self.err("unterminated string")
    }
    fn ident(&mut self) -> Option<String> {
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        (self.i > start && !self.s[start].is_ascii_digit())
            .then(|| String::from_utf8_lossy(&self.s[start..self.i]).to_string())
    }
    fn number(&mut self) -> Result<f64, String> {
        let start = self.i;
        if self.s[self.i..].starts_with(b"0x") || self.s[self.i..].starts_with(b"0X") {
            self.i += 2;
            let h = self.i;
            while self.i < self.s.len() && self.s[self.i].is_ascii_hexdigit() {
                self.i += 1;
            }
            return i64::from_str_radix(std::str::from_utf8(&self.s[h..self.i]).unwrap_or(""), 16)
                .map(|v| v as f64)
                .map_err(|e| e.to_string());
        }
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_digit() || matches!(self.s[self.i], b'.' | b'e' | b'E' | b'+' | b'-'))
        {
            if matches!(self.s[self.i], b'+' | b'-') && self.i > start && !matches!(self.s[self.i - 1], b'e' | b'E') {
                break;
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()
            .and_then(|t| t.parse().ok())
            .map_or_else(|| self.err("bad number"), Ok)
    }
    fn value(&mut self) -> Result<Lua, String> {
        if self.depth >= 64 {
            return self.err("Lua settings exceed nesting limit");
        }
        self.depth += 1;
        let result = self.value_inner();
        self.depth -= 1;
        result
    }
    fn value_inner(&mut self) -> Result<Lua, String> {
        self.skip_ws();
        let Some(&c) = self.s.get(self.i) else { return self.err("unexpected end") };
        match c {
            b'{' => self.table(),
            b'"' | b'\'' => self.string().map(Lua::Str),
            b'[' if self.long_bracket_level().is_some() => {
                let level = self.long_bracket_level().unwrap_or(0);
                self.long_string(level).map(Lua::Str)
            }
            b'-' => {
                self.i += 1;
                self.skip_ws();
                match self.value()? {
                    Lua::Num(n) => Ok(Lua::Num(-n)),
                    _ => self.err("bad negation"),
                }
            }
            b'0'..=b'9' | b'.' => self.number().map(Lua::Num),
            _ => match self.ident().as_deref() {
                Some("true") => Ok(Lua::Bool(true)),
                Some("false") => Ok(Lua::Bool(false)),
                Some("nil") => Ok(Lua::Nil),
                // a call with one string / table argument, e.g. ZSTR "…" (localisation helpers)
                Some(_) => {
                    self.skip_ws();
                    match self.s.get(self.i) {
                        Some(b'"' | b'\'' | b'{') => self.value(),
                        Some(b'(') => {
                            self.i += 1;
                            let v = self.value()?;
                            self.skip_ws();
                            if self.s.get(self.i) == Some(&b')') {
                                self.i += 1;
                            }
                            Ok(v)
                        }
                        _ => Ok(Lua::Nil),
                    }
                }
                None => self.err("unexpected character"),
            },
        }
    }
    fn table(&mut self) -> Result<Lua, String> {
        self.i += 1; // {
        let (mut arr, mut map) = (Vec::new(), Vec::new());
        loop {
            self.skip_ws();
            match self.s.get(self.i) {
                None => return self.err("unterminated table"),
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Lua::Table(arr, map));
                }
                Some(b',' | b';') => {
                    self.i += 1;
                    continue;
                }
                Some(b'[') if self.long_bracket_level().is_none() => {
                    self.i += 1;
                    let k = self.value()?;
                    self.skip_ws();
                    if self.s.get(self.i) != Some(&b']') {
                        return self.err("expected ]");
                    }
                    self.i += 1;
                    self.expect_eq()?;
                    let v = self.value()?;
                    match k {
                        Lua::Str(s) => map.push((s, v)),
                        Lua::Num(n) => map.push((format!("{n}"), v)),
                        _ => {}
                    }
                }
                _ => {
                    // `name = value`, or a positional value
                    let save = self.i;
                    if let Some(name) = self.ident() {
                        self.skip_ws();
                        if self.s.get(self.i) == Some(&b'=') && self.s.get(self.i + 1) != Some(&b'=') {
                            self.i += 1;
                            let v = self.value()?;
                            map.push((name, v));
                            continue;
                        }
                    }
                    self.i = save;
                    arr.push(self.value()?);
                }
            }
        }
    }
    fn expect_eq(&mut self) -> Result<(), String> {
        self.skip_ws();
        if self.s.get(self.i) == Some(&b'=') {
            self.i += 1;
            Ok(())
        } else {
            self.err("expected =")
        }
    }
}

/// Parse a Lua table literal, optionally preceded by `name =` or `return`.
pub(super) fn parse_lua(text: &str) -> Result<Lua, String> {
    if text.len() > 16 << 20 {
        return Err("Lua settings exceed 16 MiB".into());
    }
    let mut p = LuaParser { s: text.as_bytes(), i: 0, depth: 0 };
    p.skip_ws();
    let save = p.i;
    match p.ident().as_deref() {
        Some("return") => {}
        Some(_) => {
            p.skip_ws();
            if p.s.get(p.i) == Some(&b'=') {
                p.i += 1;
            } else {
                p.i = save;
            }
        }
        None => {}
    }
    p.value()
}

/// A localisable string `"$$$/Key/Path=Default text"` → its default text.
pub(super) fn delocalize(s: &str) -> String {
    match s.strip_prefix("$$$/") {
        Some(rest) => rest.split_once('=').map_or(rest, |(_, t)| t).to_string(),
        None => s.to_string(),
    }
}
