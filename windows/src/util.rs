use serde::{Deserialize, Serialize};

pub type Res<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    H,
    V,
}

impl Orientation {
    pub fn opposite(self) -> Self {
        match self {
            Self::H => Self::V,
            Self::V => Self::H,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Tiles,
    Accordion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

impl Direction {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "left" => Self::Left,
            "down" => Self::Down,
            "up" => Self::Up,
            "right" => Self::Right,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Down => "down",
            Self::Up => "up",
            Self::Right => "right",
        }
    }
    pub fn orientation(self) -> Orientation {
        match self {
            Self::Up | Self::Down => Orientation::V,
            Self::Left | Self::Right => Orientation::H,
        }
    }
    pub fn is_positive(self) -> bool {
        matches!(self, Self::Down | Self::Right)
    }
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }
    pub fn focus_offset(self) -> isize {
        if self.is_positive() { 1 } else { -1 }
    }
    pub fn insertion_offset(self) -> usize {
        self.is_positive() as usize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn projection(self, o: Orientation) -> f64 {
        if o == Orientation::H { self.x } else { self.y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Rect { x, y, w: w.max(0.0), h: h.max(0.0) }
    }
    pub fn max_x(&self) -> f64 {
        self.x + self.w
    }
    pub fn max_y(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> Point {
        Point { x: self.x + self.w / 2.0, y: self.y + self.h / 2.0 }
    }
    pub fn contains(&self, p: Point) -> bool {
        self.x <= p.x && p.x < self.max_x() && self.y <= p.y && p.y < self.max_y()
    }
    pub fn dimension(&self, o: Orientation) -> f64 {
        if o == Orientation::H { self.w } else { self.h }
    }
    pub fn orientation(&self) -> Orientation {
        if self.w >= self.h { Orientation::H } else { Orientation::V }
    }
    /// The closest point that belongs to the rect
    pub fn clamp(&self, p: Point) -> Point {
        Point { x: clamp(p.x, self.x, self.max_x() - 1.0), y: clamp(p.y, self.y, self.max_y() - 1.0) }
    }
    pub fn distance(&self, p: Point) -> f64 {
        let c = self.clamp(p);
        (c.x - p.x).hypot(c.y - p.y)
    }
}

/// Unlike f64::clamp, doesn't panic if the range is empty: `min` wins
pub fn clamp(v: f64, min: f64, max: f64) -> f64 {
    v.min(max).max(min)
}

// ---- Strings

/// "10" sorts after "9", and numbers sort before letters
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Segment {
    Number(u128),
    Str(String),
}

pub fn logical_segments(s: &str) -> Vec<Segment> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut is_number = false;
    let mut flush = |current: &mut String| {
        if !current.is_empty() {
            result.push(current.parse().map(Segment::Number).unwrap_or_else(|_| Segment::Str(current.clone())));
            current.clear();
        }
    };
    for c in s.chars() {
        if c.is_ascii_digit() != is_number {
            flush(&mut current);
            is_number = c.is_ascii_digit();
        }
        current.push(c);
    }
    flush(&mut current);
    result
}

pub fn join_errors<S: AsRef<str>>(errors: &[S]) -> String {
    let format = |e: &S| {
        let lines = e.as_ref().split('\n').filter(|l| !l.is_empty());
        lines.enumerate().map(|(i, l)| format!("{}{l}", if i == 0 { "ERROR: " } else { "       " })).collect::<Vec<_>>().join("\n")
    };
    errors.iter().map(format).collect::<Vec<_>>().join("\n")
}

pub fn join_args<S: AsRef<str>>(args: &[S]) -> String {
    let quote = |arg: &S| {
        let arg = arg.as_ref();
        match (arg.contains('\''), arg.contains('"')) {
            (false, true) => format!("'{arg}'"),
            (true, false) => format!("\"{arg}\""),
            (true, true) => format!("\"{}\"", arg.replace('\'', "\\'").replace('"', "\\\"")),
            _ if arg.contains(char::is_whitespace) => format!("'{arg}'"),
            _ => arg.to_string(),
        }
    };
    args.iter().map(quote).collect::<Vec<_>>().join(" ")
}

pub fn prefix_lines(s: &str, prefix: &str) -> String {
    s.split('\n').map(|l| format!("{prefix}{l}")).collect::<Vec<_>>().join("\n")
}

#[derive(Clone, Debug, PartialEq)]
pub enum RawToken {
    Literal(String),
    Var(String),
}

/// Parses "foo %{var} bar"
pub fn interpolation_tokens(s: &str, marker: char) -> Res<Vec<RawToken>> {
    let mut result = Vec::new();
    let mut literal = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != marker || chars.peek() != Some(&'{') {
            literal.push(c);
            continue;
        }
        chars.next();
        if !literal.is_empty() {
            result.push(RawToken::Literal(std::mem::take(&mut literal)));
        }
        let mut var = String::new();
        loop {
            match chars.next() {
                None => return Err("Unbalanced curly braces".into()),
                Some('}') => break,
                Some('{') => {
                    return Err(format!("Can't parse '{var}{{' inside interpolation (Open curly brace is invalid character)"))
                }
                Some(c) if c == marker => {
                    return Err(format!("Can't parse '{var}{marker}' inside interpolation ('{marker}' is disallowed character)"))
                }
                Some(c) => var.push(c),
            }
        }
        result.push(RawToken::Var(var));
    }
    if !literal.is_empty() {
        result.push(RawToken::Literal(literal));
    }
    Ok(result)
}

#[derive(Clone, Debug)]
pub struct Regex {
    pub origin: String,
    regex: regex::Regex,
}

impl Regex {
    pub fn new(s: &str) -> Res<Self> {
        let regex = regex::RegexBuilder::new(s).case_insensitive(true).build();
        regex.map(|regex| Regex { origin: s.into(), regex }).map_err(|e| format!("Can't parse '{s}' regex: {e}"))
    }
    pub fn matches(&self, s: &str) -> bool {
        self.regex.is_match(s)
    }
}

impl PartialEq for Regex {
    fn eq(&self, other: &Self) -> bool {
        self.origin == other.origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_names_are_sorted_logically() {
        let mut names = ["B", "10", "A", "9", "a10", "a9"];
        names.sort_by_key(|n| logical_segments(n));
        assert_eq!(names, ["9", "10", "A", "B", "a9", "a10"]);
    }

    #[test]
    fn interpolation() {
        use RawToken::*;
        assert_eq!(interpolation_tokens("a %{b}%c%", '%'), Ok(vec![Literal("a ".into()), Var("b".into()), Literal("%c%".into())]));
        assert_eq!(interpolation_tokens("%%{b}", '%'), Ok(vec![Literal("%".into()), Var("b".into())]));
        assert_eq!(interpolation_tokens("%{b", '%'), Err("Unbalanced curly braces".into()));
    }
}
