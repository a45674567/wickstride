//! Indentation-sensitive statements and precedence-climbing expression parser.
//! Call sites get stable IDs for independent persistent series and function frames.
use super::runtime::Value;
use std::collections::{HashMap, HashSet};

pub type Block = Vec<(usize, Stmt)>;
pub struct Program {
    pub body: Block,
    pub functions: HashMap<String, (Vec<String>, Block)>,
    pub histories: HashSet<String>,
}
pub enum Stmt {
    Eval(Expr),
    Assign(Vec<String>, bool, String, Expr),
    If(Expr, Block, Block),
    For(String, Expr, Expr, Block),
    Break,
    Switch(Expr, Vec<(Option<Expr>, Expr)>),
}
pub enum Expr {
    Literal(Value),
    Name(String),
    At(String, Box<Expr>),
    SeriesAt(usize, Box<Expr>, Box<Expr>),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Choose(Box<Expr>, Box<Expr>, Box<Expr>),
    Tuple(Vec<Expr>),
    Call(usize, String, Vec<(String, Expr)>),
}

fn tokens(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        let mut s = c.to_string();
        if c == '"' || c == '\'' {
            loop {
                let ch = chars.next().ok_or("Unclosed string")?;
                if ch == c {
                    break;
                }
                s.push(if ch == '\\' {
                    match chars.next().ok_or("Incomplete escape")? {
                        'n' => '\n',
                        't' => '\t',
                        x => x,
                    }
                } else {
                    ch
                });
            }
            s.replace_range(..1, "\"");
        } else if c.is_alphanumeric()
            || c == '_'
            || c == '#'
            || (c == '.' && chars.peek().is_some_and(char::is_ascii_digit))
        {
            while let Some(&ch) = chars.peek() {
                if ch.is_alphanumeric() || ch == '_' || ch == '.' {
                    s.push(ch);
                    chars.next();
                } else {
                    break;
                }
            }
        } else if let Some(&ch) = chars.peek()
            && ((ch == '=' && "=!:<>+-*/".contains(c)) || c == '=' && ch == '>')
        {
            s.push(ch);
            chars.next();
        }
        out.push(s);
        if out.len() > 512 {
            return Err("Statement too long".into());
        }
    }
    Ok(out)
}

struct Cursor<'a> {
    ts: &'a [String],
    at: usize,
    next_id: &'a mut usize,
    histories: &'a mut HashSet<String>,
}
impl Cursor<'_> {
    fn peek(&self) -> &str {
        self.ts.get(self.at).map_or("", String::as_str)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Result<(), String> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(format!("Expected {s}, found {}", self.peek()))
        }
    }
    fn take(&mut self) -> Result<String, String> {
        let s = self.ts.get(self.at).ok_or("Missing expression")?.clone();
        self.at += 1;
        Ok(s)
    }
    fn done(&self) -> Result<(), String> {
        if self.peek().is_empty() {
            Ok(())
        } else {
            Err(format!("Unexpected token {}", self.peek()))
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Result<Expr, String> {
        if depth >= 32 {
            return Err("Expression nesting limit".into());
        }
        let token = self.take()?;
        let mut lhs = match token.as_str() {
            "(" => {
                let e = self.expr(0, depth + 1)?;
                self.expect(")")?;
                e
            }
            "[" => {
                let mut values = vec![];
                while !self.eat("]") {
                    values.push(self.expr(0, depth + 1)?);
                    if !self.eat(",") {
                        self.expect("]")?;
                        break;
                    }
                }
                Expr::Tuple(values)
            }
            "-" | "+" | "not" => Expr::Unary(token, Box::new(self.expr(8, depth + 1)?)),
            s if s.starts_with('"') => Expr::Literal(Value::text(&s[1..])),
            s if s.starts_with('#') => {
                let n = u32::from_str_radix(&s[1..], 16).map_err(|_| "Invalid color")?;
                Expr::Literal(Value::Num(match s.len() {
                    7 => (n << 8) | 255,
                    9 => n,
                    _ => return Err("Invalid color".into()),
                } as f64))
            }
            s if s.parse::<f64>().is_ok() => Expr::Literal(Value::Num(s.parse().unwrap())),
            s if s.starts_with(|c: char| c.is_alphabetic() || c == '_') => {
                if s == "array.new" && self.eat("<") {
                    self.take()?;
                    self.expect(">")?;
                }
                if self.eat("(") {
                    self.call(token, vec![], depth)?
                } else {
                    Expr::Name(token)
                }
            }
            _ => return Err(format!("Unexpected token {token}")),
        };
        let mut chain = 0;
        loop {
            chain += 1;
            if chain > 32 {
                return Err("Expression too long".into());
            }
            if self.eat(".") {
                let method = self.take()?;
                self.expect("(")?;
                lhs = self.call(method, vec![(String::new(), lhs)], depth)?;
                continue;
            }
            if self.eat("[") {
                let offset = Box::new(self.expr(0, depth + 1)?);
                lhs = if let Expr::Name(name) = lhs {
                    self.histories.insert(name.clone());
                    Expr::At(name, offset)
                } else {
                    *self.next_id += 1;
                    Expr::SeriesAt(*self.next_id, Box::new(lhs), offset)
                };
                self.expect("]")?;
                continue;
            }
            let prec = match self.peek() {
                "?" => 1,
                "or" => 2,
                "and" => 3,
                "==" | "!=" => 4,
                ">" | "<" | ">=" | "<=" => 5,
                "+" | "-" => 6,
                "*" | "/" | "%" => 7,
                _ => break,
            };
            if prec < min {
                break;
            }
            let op = self.take()?;
            if op == "?" {
                let yes = self.expr(0, depth + 1)?;
                self.expect(":")?;
                let no = self.expr(0, depth + 1)?;
                lhs = Expr::Choose(Box::new(lhs), Box::new(yes), Box::new(no));
            } else {
                lhs = Expr::Binary(op, Box::new(lhs), Box::new(self.expr(prec + 1, depth + 1)?));
            }
        }
        Ok(lhs)
    }
    fn call(
        &mut self,
        name: String,
        mut args: Vec<(String, Expr)>,
        depth: u8,
    ) -> Result<Expr, String> {
        while !self.eat(")") {
            let key = if self.ts.get(self.at + 1).is_some_and(|s| s == "=") {
                let k = self.take()?;
                self.at += 1;
                k
            } else {
                String::new()
            };
            args.push((key, self.expr(0, depth + 1)?));
            if !self.eat(",") {
                self.expect(")")?;
                break;
            }
        }
        *self.next_id += 1;
        Ok(Expr::Call(*self.next_id, name, args))
    }
}
struct Line {
    no: usize,
    indent: usize,
    ts: Vec<String>,
}
struct Parser {
    lines: std::collections::VecDeque<Line>,
    id: usize,
    program: Program,
}
impl Parser {
    fn inner_indent(&self, parent: usize) -> Result<usize, String> {
        self.lines
            .front()
            .map(|l| l.indent)
            .filter(|i| *i > parent)
            .ok_or("Expected an indented block".into())
    }
    fn block(&mut self, indent: usize, depth: usize) -> Result<Block, String> {
        if depth > 24 {
            return Err("Block nesting limit".into());
        }
        let mut out = vec![];
        while let Some(l) = self.lines.front() {
            if l.indent < indent {
                break;
            }
            if l.indent > indent {
                return Err(format!("Line {}: unexpected indent", l.no));
            }
            let line = self.lines.pop_front().unwrap();
            let n = line.no;
            if let Some(s) = self
                .statement(line, depth)
                .map_err(|e| format!("Line {n}: {e}"))?
            {
                out.push((n, s));
            }
        }
        Ok(out)
    }
    fn statement(&mut self, line: Line, depth: usize) -> Result<Option<Stmt>, String> {
        if depth > 24 {
            return Err("Block nesting limit".into());
        }
        let Line { no, indent, ts } = line;
        let mut c = Cursor {
            ts: &ts,
            at: 0,
            next_id: &mut self.id,
            histories: &mut self.program.histories,
        };
        let stmt = if c.eat("if") {
            let cond = c.expr(0, 0)?;
            c.done()?;
            let yes = self.block(self.inner_indent(indent)?, depth + 1)?;
            let mut no = vec![];
            if let Some(mut line) = self
                .lines
                .pop_front_if(|l| l.indent == indent && l.ts[0] == "else")
            {
                line.ts.remove(0);
                if line.ts.is_empty() {
                    no = self.block(self.inner_indent(indent)?, depth + 1)?;
                } else if line.ts[0] == "if" {
                    let n = line.no;
                    if let Some(s) = self.statement(line, depth + 1)? {
                        no.push((n, s));
                    }
                } else {
                    return Err("Expected else if".into());
                }
            }
            Stmt::If(cond, yes, no)
        } else if c.eat("for") {
            let name = c.take()?;
            c.expect("=")?;
            let from = c.expr(0, 0)?;
            c.expect("to")?;
            let to = c.expr(0, 0)?;
            c.done()?;
            Stmt::For(
                name,
                from,
                to,
                self.block(self.inner_indent(indent)?, depth + 1)?,
            )
        } else if c.eat("break") {
            c.done()?;
            Stmt::Break
        } else if c.eat("switch") {
            let value = c.expr(0, 0)?;
            c.done()?;
            let inner = self.inner_indent(indent)?;
            let mut cases = vec![];
            while self.lines.front().is_some_and(|l| l.indent == inner) {
                let l = self.lines.pop_front().unwrap();
                let mut c = Cursor {
                    ts: &l.ts,
                    at: 0,
                    next_id: &mut self.id,
                    histories: &mut self.program.histories,
                };
                let matcher = if c.peek() == "=>" {
                    None
                } else {
                    Some(c.expr(0, 0)?)
                };
                c.expect("=>")?;
                cases.push((matcher, c.expr(0, 0)?));
                c.done()?;
            }
            Stmt::Switch(value, cases)
        } else if ts.iter().any(|s| s == "=>") {
            let name = c.take()?;
            c.expect("(")?;
            let mut params = vec![];
            while !c.eat(")") {
                params.push(c.take()?);
                if !c.eat(",") {
                    c.expect(")")?;
                    break;
                }
            }
            c.expect("=>")?;
            let body = if c.peek().is_empty() {
                self.block(self.inner_indent(indent)?, depth + 1)?
            } else {
                let e = c.expr(0, 0)?;
                c.done()?;
                vec![(no, Stmt::Eval(e))]
            };
            if self
                .program
                .functions
                .insert(name, (params, body))
                .is_some()
            {
                return Err("Duplicate function".into());
            }
            return Ok(None);
        } else {
            let persist = c.eat("var");
            if matches!(
                c.peek(),
                "float"
                    | "int"
                    | "bool"
                    | "string"
                    | "line"
                    | "linefill"
                    | "box"
                    | "label"
                    | "color"
                    | "array"
            ) && ts.get(c.at + 1).is_some_and(|x| {
                x == "<" || x.starts_with(|ch: char| ch.is_alphabetic() || ch == '_')
            }) {
                c.take()?;
                if c.eat("<") {
                    c.take()?;
                    c.expect(">")?;
                }
            }
            let mut targets = vec![];
            if c.peek() == "[" && ts.iter().any(|s| s == "=") {
                c.take()?;
                loop {
                    targets.push(c.take()?);
                    if !c.eat(",") {
                        break;
                    }
                }
                c.expect("]")?;
            } else if ts
                .get(c.at + 1)
                .is_some_and(|s| matches!(s.as_str(), "=" | ":=" | "+=" | "-=" | "*=" | "/="))
            {
                targets.push(c.take()?);
            }
            let result = if targets.is_empty() {
                Stmt::Eval(c.expr(0, 0)?)
            } else {
                let op = c.take()?;
                Stmt::Assign(targets, persist, op, c.expr(0, 0)?)
            };
            c.done()?;
            result
        };
        Ok(Some(stmt))
    }
}

pub fn parse(source: &str) -> Result<Program, String> {
    let mut lines = std::collections::VecDeque::new();
    for src in [include_str!("standard.pine"), source] {
        let mut balance = 0i32;
        let mut current = Line {
            no: 0,
            indent: 0,
            ts: vec![],
        };
        for (i, raw) in src.lines().enumerate() {
            let ts = tokens(raw).map_err(|e| format!("Line {}: {e}", i + 1))?;
            if ts.is_empty() {
                continue;
            }
            if current.ts.is_empty() {
                current.indent = raw.len() - raw.trim_start().len();
                current.no = i + 1;
            }
            for t in &ts {
                match t.as_str() {
                    "(" | "[" => balance += 1,
                    ")" | "]" => balance -= 1,
                    _ => {}
                }
            }
            current.ts.extend(ts);
            if current.ts.len() > 512 {
                return Err("Statement too long".into());
            }
            if balance == 0 {
                lines.push_back(current);
                current = Line {
                    no: 0,
                    indent: 0,
                    ts: vec![],
                };
            }
        }
        if balance != 0 {
            return Err("Unbalanced brackets".into());
        }
    }
    let mut parser = Parser {
        lines,
        id: 0,
        program: Program {
            body: vec![],
            functions: HashMap::new(),
            histories: HashSet::new(),
        },
    };
    parser.program.body = parser.block(0, 0)?;
    Ok(parser.program)
}
