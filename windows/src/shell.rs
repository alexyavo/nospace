//! The command syntax: `a && b || c; (d | e)`. See ../../grammar/commands-bnf-grammar.txt

use crate::util::Res;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Shell<T> {
    #[default]
    Empty,
    Cmd(T),
    Pipe(Vec<Shell<T>>),
    And(Vec<Shell<T>>),
    Or(Vec<Shell<T>>),
    Seq(Vec<Shell<T>>),
}

impl<T> Shell<T> {
    pub fn compound(mut elems: Vec<Self>, constructor: fn(Vec<Self>) -> Self) -> Self {
        match elems.len() {
            0 => Shell::Empty,
            1 => elems.remove(0),
            _ => constructor(elems),
        }
    }

    pub fn try_map<R, E>(self, f: &mut impl FnMut(T) -> Result<R, E>) -> Result<Shell<R>, E> {
        fn all<T, R, E>(it: Vec<Shell<T>>, f: &mut impl FnMut(T) -> Result<R, E>) -> Result<Vec<Shell<R>>, E> {
            let mut result = Vec::with_capacity(it.len());
            for x in it {
                result.push(x.try_map(f)?);
            }
            Ok(result)
        }
        Ok(match self {
            Shell::Empty => Shell::Empty,
            Shell::Cmd(it) => Shell::Cmd(f(it)?),
            Shell::Pipe(it) => Shell::Pipe(all(it, f)?),
            Shell::And(it) => Shell::And(all(it, f)?),
            Shell::Or(it) => Shell::Or(all(it, f)?),
            Shell::Seq(it) => Shell::Seq(all(it, f)?),
        })
    }

    pub fn flatten(&self) -> Vec<&T> {
        match self {
            Shell::Empty => vec![],
            Shell::Cmd(it) => vec![it],
            Shell::Pipe(it) | Shell::And(it) | Shell::Or(it) | Shell::Seq(it) => it.iter().flat_map(|x| x.flatten()).collect(),
        }
    }

    fn precedence(&self) -> u8 {
        match self {
            Shell::Empty | Shell::Cmd(_) => u8::MAX,
            Shell::Pipe(_) => 4,
            Shell::And(_) => 3,
            Shell::Or(_) => 2,
            Shell::Seq(_) => 1,
        }
    }

    pub fn describe(&self, stringify: &dyn Fn(&T) -> String) -> String {
        let join = |it: &[Shell<T>], separator: &str| {
            let render = |child: &Shell<T>| {
                let desc = child.describe(stringify);
                if child.precedence() < self.precedence() { format!("({desc})") } else { desc }
            };
            it.iter().map(render).collect::<Vec<_>>().join(separator)
        };
        match self {
            Shell::Empty => String::new(),
            Shell::Cmd(it) => stringify(it),
            Shell::Pipe(it) => join(it, " | "),
            Shell::And(it) => join(it, " && "),
            Shell::Or(it) => join(it, " || "),
            Shell::Seq(it) => join(it, "; "),
        }
    }
}

// ---- Lexer

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    pub line: usize,
    pub column: usize,
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Line {} Column {}", self.line, self.column)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    End,
    Word(String),
    And,
    Or,
    Pipe,
    LParen,
    RParen,
    Semicolon,
    Newline,
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Token::End => "End of input",
            Token::Word(w) => w,
            Token::And => "&&",
            Token::Or => "||",
            Token::Pipe => "|",
            Token::LParen => "(",
            Token::RParen => ")",
            Token::Semicolon => ";",
            Token::Newline => "\n",
        })
    }
}

type Tokens = Vec<(Location, Token)>;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Comment,
    Quoted(char),
    Backslash,
    Bare,
    Skip,
    AfterQuoted,
}

pub fn lex(s: &str) -> Res<Tokens> {
    const RESERVED: &str = "()$~&?*!\\|<>`'\"#\n";
    let mut location = Location { line: 1, column: 1 };
    let mut chars = Vec::new();
    // The synthetic trailing space flushes the last word
    for c in s.replace("\r\n", "\n").chars().chain([' ']) {
        chars.push((location, c));
        if c == '\n' {
            location = Location { line: location.line + 1, column: 1 };
        } else {
            location.column += 1;
        }
    }

    let mut result: Tokens = Vec::new();
    let mut word = String::new();
    let mut word_location = Location { line: 1, column: 1 };
    let mut state = State::Skip;
    let mut index = 0;

    fn flush_bare(result: &mut Tokens, word: &mut String, at: Location) -> Res<()> {
        if word.is_empty() {
            return Ok(());
        }
        if word != "~=" {
            if let Some(c) = word.chars().find(|c| RESERVED.contains(*c)) {
                return Err(format!(
                    "{at}: Bare word '{word}' contains reserved character: {c}. Please quote the bare word if you want to use the character."
                ));
            }
        }
        result.push((at, Token::Word(std::mem::take(word))));
        Ok(())
    }

    while let Some(&(at, c)) = chars.get(index) {
        index += 1;
        let next = chars.get(index).map(|x| x.1);
        match state {
            State::Comment => {
                if c == '\n' {
                    result.push((at, Token::Newline));
                    state = State::Skip;
                }
                continue;
            }
            State::Quoted(quote) => {
                if c == quote {
                    result.push((word_location, Token::Word(std::mem::take(&mut word))));
                    state = State::AfterQuoted;
                } else {
                    word.push(c);
                }
                continue;
            }
            State::Backslash => {
                match c {
                    '#' => {
                        while chars.get(index).is_some_and(|x| x.1 != '\n') {
                            index += 1;
                        }
                    }
                    '\n' => state = State::Skip,
                    c if c.is_whitespace() => {}
                    c => {
                        return Err(format!(
                            "{at}: backslash can be followed only by whitespaces, newlines and comments, but it is followed by '{c}'."
                        ))
                    }
                }
                continue;
            }
            State::Bare | State::Skip | State::AfterQuoted => {}
        }
        if state == State::AfterQuoted && c != '\n' && c.is_whitespace() {
            state = State::Skip;
            continue;
        }
        let operator = match (c, next) {
            ('\n', _) => Some(Token::Newline),
            ('&', Some('&')) => Some(Token::And),
            ('|', Some('|')) => Some(Token::Or),
            ('|', _) => Some(Token::Pipe),
            (';', _) => Some(Token::Semicolon),
            ('(', _) => Some(Token::LParen),
            (')', _) => Some(Token::RParen),
            _ => None,
        };
        if let Some(operator) = operator {
            flush_bare(&mut result, &mut word, word_location)?;
            if matches!(operator, Token::And | Token::Or) {
                index += 1;
            }
            result.push((at, operator));
            state = State::Skip;
            continue;
        }
        match c {
            '\\' if next == Some('#') => return Err(format!("{at}: Please put a space between backslash and a comment start")),
            '\\' => {
                flush_bare(&mut result, &mut word, word_location)?;
                state = State::Backslash;
            }
            '#' => {
                flush_bare(&mut result, &mut word, word_location)?;
                state = State::Comment;
            }
            '\'' | '"' if state == State::Skip => {
                state = State::Quoted(c);
                word_location = at;
            }
            '\'' | '"' => return Err(format!("{at}: Please put a space in front of the quote character.")),
            _ if state == State::AfterQuoted => return Err(format!("{at}: Please put a space after closing quote.")),
            c if c.is_whitespace() => {
                flush_bare(&mut result, &mut word, word_location)?;
                state = State::Skip;
            }
            c => {
                if state == State::Skip {
                    state = State::Bare;
                    word_location = at;
                }
                word.push(c);
            }
        }
    }
    let end = chars.last().unwrap().0;
    if let State::Quoted(quote) = state {
        return Err(format!("{end}: Last quote {quote} isn't closed."));
    }
    result.push((end, Token::End));
    for pair in result.windows(2) {
        if pair[0].1 == Token::Newline && matches!(pair[1].1, Token::And | Token::Or | Token::Pipe) {
            return Err(format!("{}: Please escape newline with backslash character.", pair[0].0));
        }
    }
    Ok(result)
}

// ---- Parser

pub fn parse(s: &str) -> Res<Shell<Vec<String>>> {
    let tokens = lex(s)?;
    if tokens.len() == 1 {
        return Ok(Shell::Empty);
    }
    let mut parser = Parser { tokens, index: 0 };
    let result = parser.seq()?;
    let (at, token) = parser.current();
    if *token != Token::End {
        return Err(format!("{at}: Unexpected token '{token}'"));
    }
    Ok(result)
}

struct Parser {
    tokens: Tokens,
    index: usize,
}

type Words = Shell<Vec<String>>;

impl Parser {
    fn current(&self) -> &(Location, Token) {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn seq(&mut self) -> Res<Words> {
        let mut result = vec![self.or()?];
        while matches!(self.current().1, Token::Semicolon | Token::Newline) {
            let mut saw_semicolon = false;
            while matches!(self.current().1, Token::Semicolon | Token::Newline) {
                saw_semicolon |= self.current().1 == Token::Semicolon;
                self.index += 1;
            }
            if matches!(self.current().1, Token::Word(_) | Token::LParen) {
                if !saw_semicolon {
                    return Err(format!("{}: Please use explicit semicolon in place of a newline", self.current().0));
                }
                result.push(self.or()?);
            }
        }
        Ok(Shell::compound(result, Shell::Seq))
    }

    fn binary(&mut self, op: Token, descent: fn(&mut Self) -> Res<Words>, constructor: fn(Vec<Words>) -> Words) -> Res<Words> {
        let mut result = vec![descent(self)?];
        while self.current().1 == op {
            self.index += 1;
            result.push(descent(self)?);
        }
        Ok(Shell::compound(result, constructor))
    }

    fn or(&mut self) -> Res<Words> {
        self.binary(Token::Or, Self::and, Shell::Or)
    }

    fn and(&mut self) -> Res<Words> {
        self.binary(Token::And, Self::pipe, Shell::And)
    }

    fn pipe(&mut self) -> Res<Words> {
        if self.current().1 != Token::LParen {
            return self.binary(Token::Pipe, Self::cmd, Shell::Pipe);
        }
        self.index += 1;
        let result = self.seq()?;
        let (at, token) = self.current();
        if *token != Token::RParen {
            return Err(format!("{at}: Expected ')'. Got: '{token}'"));
        }
        self.index += 1;
        Ok(result)
    }

    fn cmd(&mut self) -> Res<Words> {
        let mut words = Vec::new();
        while let (_, Token::Word(word)) = self.current() {
            words.push(word.clone());
            self.index += 1;
        }
        if words.is_empty() {
            let (at, token) = self.current();
            return Err(format!("{at}: Expected at least one word. Got: {token}"));
        }
        Ok(Shell::Cmd(words))
    }
}

/// Ported from ShellLexerTest.swift and ShellParserTest.swift
#[cfg(test)]
mod tests {
    use super::*;

    fn lexed(s: &str) -> String {
        let show = |(at, t): &(Location, Token)| match t {
            Token::Word(w) => format!("{}:{}'{w}'", at.line, at.column),
            Token::End => format!("{}:{}$", at.line, at.column),
            t => format!("{}:{}{}", at.line, at.column, if *t == Token::Newline { "N".into() } else { t.to_string() }),
        };
        lex(s).unwrap().iter().map(show).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn lexer() {
        for (input, expected) in [
            ("echo  foo", "1:1'echo' 1:7'foo' 1:10$"),
            ("echo 'foo' &&", "1:1'echo' 1:6'foo' 1:12&& 1:14$"),
            ("echo 'foo' \\ \n&&", "1:1'echo' 1:6'foo' 2:1&& 2:3$"),
            ("echo ''", "1:1'echo' 1:6'' 1:8$"),
            ("", "1:1$"),
            ("# hello", "1:8$"),
            ("echo#nospace", "1:1'echo' 1:13$"),
            ("echo # hi\nfoo", "1:1'echo' 1:10N 2:1'foo' 2:4$"),
            ("echo \"it's\"", "1:1'echo' 1:6'it's' 1:12$"),
            ("a|b", "1:1'a' 1:2| 1:3'b' 1:4$"),
            ("a||b", "1:1'a' 1:2|| 1:4'b' 1:5$"),
            ("(echo)", "1:1( 1:2'echo' 1:6) 1:7$"),
            ("echo \\\n foo", "1:1'echo' 2:2'foo' 2:5$"),
            ("echo foo\n", "1:1'echo' 1:6'foo' 1:9N 2:1$"),
            ("test %{app-bundle-id} ~= foo", "1:1'test' 1:6'%{app-bundle-id}' 1:23'~=' 1:26'foo' 1:29$"),
        ] {
            assert_eq!(lexed(input), expected, "{input}");
        }
    }

    #[test]
    fn lexer_errors() {
        for (input, expected) in [
            ("echo 'foo'\n &&", "Line 1 Column 11: Please escape newline with backslash character."),
            ("echo 'foo", "Line 1 Column 10: Last quote ' isn't closed."),
            ("echo foo'bar'", "Line 1 Column 9: Please put a space in front of the quote character."),
            ("echo 'foo'bar", "Line 1 Column 11: Please put a space after closing quote."),
            ("echo $foo", "Line 1 Column 6: Bare word '$foo' contains reserved character: $. Please quote the bare word if you want to use the character."),
            ("echo \\a", "Line 1 Column 7: backslash can be followed only by whitespaces, newlines and comments, but it is followed by 'a'."),
            ("echo \\#foo", "Line 1 Column 6: Please put a space between backslash and a comment start"),
        ] {
            assert_eq!(lex(input), Err(expected.into()), "{input}");
        }
    }

    #[test]
    fn parser() {
        // Words are joined with '_', so that the structure is visible
        fn show(s: &Shell<Vec<String>>) -> String {
            let list = |name: &str, it: &[Shell<Vec<String>>]| format!("{name}[{}]", it.iter().map(show).collect::<Vec<_>>().join(" "));
            match s {
                Shell::Empty => "empty".into(),
                Shell::Cmd(w) => w.join("_"),
                Shell::Pipe(it) => list("pipe", it),
                Shell::And(it) => list("and", it),
                Shell::Or(it) => list("or", it),
                Shell::Seq(it) => list("seq", it),
            }
        }
        for (input, expected) in [
            ("echo foo && bar", "and[echo_foo bar]"),
            ("foo && bar || baz", "or[and[foo bar] baz]"),
            ("foo || bar && baz", "or[foo and[bar baz]]"),
            ("foo || \\\n bar || \\ # comment\n baz \\\n || duh \\ # comment\n || qux", "or[foo bar baz duh qux]"),
            ("# only a comment", "empty"),
            ("a | b && c || d", "or[and[pipe[a b] c] d]"),
            ("a;;b", "seq[a b]"),
            ("((foo))", "foo"),
            ("(a || b) && (c || d)", "and[or[a b] or[c d]]"),
            ("foo bar;\nbaz", "seq[foo_bar baz]"),
            ("foo\n\n;\n", "foo"),
        ] {
            assert_eq!(show(&parse(input).unwrap()), expected, "{input}");
        }
        for (input, expected) in [
            ("foo ||\n    bar", "Line 1 Column 7: Expected at least one word. Got: \n"),
            ("foo\nbar", "Line 2 Column 1: Please use explicit semicolon in place of a newline"),
            ("foo &&", "Line 1 Column 7: Expected at least one word. Got: End of input"),
            ("()", "Line 1 Column 2: Expected at least one word. Got: )"),
            ("(foo", "Line 1 Column 5: Expected ')'. Got: 'End of input'"),
            ("foo)", "Line 1 Column 4: Unexpected token ')'"),
            ("(foo) | bar", "Line 1 Column 7: Unexpected token '|'"),
        ] {
            assert_eq!(parse(input).unwrap_err(), expected, "{input}");
        }
    }

    #[test]
    fn description_keeps_the_structure() {
        for s in ["a && b || c", "a || b; c && d", "(a || b) && c", "a && (b || c)", "(a; b) || c", ""] {
            assert_eq!(parse(s).unwrap().describe(&|w| w.join(" ")), s);
        }
    }
}
