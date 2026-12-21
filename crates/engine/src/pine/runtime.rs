use super::{
    Bar, Label, Output, Plot, Segment,
    parser::{Block, Expr, Program, Stmt},
    strategy::Broker,
    ta,
};
use Value::*;
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};
type Result<T> = std::result::Result<T, String>;
type Site = (usize, usize);
const NA: Value = Num(f64::NAN);
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Text(Rc<str>),
    Tuple(Rc<[Value]>),
    Array(usize),
    Object(usize),
}
impl Value {
    pub fn text(s: &str) -> Self {
        Text(s.into())
    }
    pub fn n(&self) -> f64 {
        if let Num(v) = self { *v } else { f64::NAN }
    }
    pub fn yes(&self) -> bool {
        self.n().is_finite() && self.n() != 0.
    }
    pub fn string(&self) -> String {
        match self {
            Text(s) => s.to_string(),
            Num(n) if n.is_finite() => n.to_string(),
            _ => "na".into(),
        }
    }
    fn flag(v: bool) -> Self {
        Num(if v { 1. } else { 0. })
    }
}
pub struct Args<'a>(pub Vec<(&'a str, Value)>);
impl Args<'_> {
    pub fn get(&self, i: usize) -> &Value {
        self.0.get(i).map_or(&NA, |v| &v.1)
    }
    pub fn named(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|a| a.0 == key).map(|a| &a.1)
    }
    pub fn param(&self, key: &str, i: usize) -> &Value {
        self.named(key)
            .or_else(|| self.0.get(i).filter(|v| v.0.is_empty()).map(|v| &v.1))
            .unwrap_or(&NA)
    }
    pub fn number(&self, key: &str, default: f64) -> f64 {
        self.named(key).map_or(default, Value::n)
    }
    pub fn n(&self, i: usize) -> f64 {
        self.get(i).n()
    }
}
fn binary(op: &str, a: Value, b: Value) -> Result<Value> {
    let (x, y) = (a.n(), b.n());
    Ok(match op {
        "==" => Value::flag(a == b),
        "!=" => Value::flag(
            a != b && !matches!(a,Num(n) if n.is_nan()) && !matches!(b,Num(n) if n.is_nan()),
        ),
        ">" => Value::flag(x > y),
        "<" => Value::flag(x < y),
        ">=" => Value::flag(x >= y),
        "<=" => Value::flag(x <= y),
        "and" => Value::flag(a.yes() && b.yes()),
        "or" => Value::flag(a.yes() || b.yes()),
        "+" if matches!(a, Text(_)) || matches!(b, Text(_)) => {
            let mut s = a.string();
            s.push_str(&b.string());
            if s.len() > 4096 {
                return Err("String limit".into());
            }
            Value::text(&s)
        }
        "+" => Num(x + y),
        "-" => Num(x - y),
        "*" => Num(x * y),
        "/" if y != 0. => Num(x / y),
        "%" if y != 0. => Num(x % y),
        "/" | "%" => NA,
        _ => return Err(format!("Unsupported operator {op}")),
    })
}
#[derive(Default)]
struct Frame {
    vars: HashMap<String, Value>,
    history: HashMap<String, Vec<f64>>,
    children: HashMap<usize, usize>,
}
#[derive(Default)]
struct Drawings {
    lines: BTreeMap<usize, Segment>,
    boxes: BTreeMap<usize, Segment>,
    labels: BTreeMap<usize, Label>,
    next: usize,
    limits: [usize; 3],
}
fn insert<T>(store: &mut BTreeMap<usize, T>, id: usize, val: T, max: usize) {
    store.insert(id, val);
    if store.len() > max {
        store.pop_first();
    }
}
impl Drawings {
    fn object(&mut self, name: &str, a: &Args, bars: &[Bar]) -> Result<Value> {
        let id = self.next;
        self.next += 1;
        match name {
            "line.new" | "box.new" => {
                if !(0..4).all(|i| a.n(i).is_finite()) {
                    return Ok(NA);
                }
                let obj = Segment {
                    a: a.n(0).clamp(0., 1e6) as i32,
                    y: a.n(1),
                    b: a.n(2).clamp(0., 1e6) as i32,
                    z: a.n(3),
                    is_box: name == "box.new",
                };
                if obj.is_box {
                    insert(&mut self.boxes, id, obj, self.limits[1])
                } else {
                    insert(&mut self.lines, id, obj, self.limits[0])
                }
            }
            "label.new" => {
                let x = a.n(0) as usize;
                if x >= bars.len() || a.n(0) < 0. || !a.n(0).is_finite() {
                    return Ok(NA);
                }
                let y = match a.named("yloc").map(Value::n) {
                    Some(1.) => bars[x].h,
                    Some(-1.) => bars[x].l,
                    _ => a.n(1),
                };
                if y.is_finite() {
                    insert(
                        &mut self.labels,
                        id,
                        Label {
                            x,
                            y,
                            text: a.get(2).string(),
                        },
                        self.limits[2],
                    );
                }
            }
            "delete" | "line.delete" | "box.delete" | "label.delete" | "linefill.delete" => {
                if let Object(k) = a.get(0) {
                    self.lines.remove(k);
                    self.boxes.remove(k);
                    self.labels.remove(k);
                }
                return Ok(NA);
            }
            "set_xy2" | "line.set_xy2" => {
                if let Object(k) = a.get(0)
                    && let Some(l) = self.lines.get_mut(k)
                    && a.n(2).is_finite()
                {
                    l.b = a.n(1).clamp(0., 1e6) as i32;
                    l.z = a.n(2);
                }
                return Ok(NA);
            }
            "set_right" | "box.set_right" => {
                if let Object(k) = a.get(0)
                    && let Some(b) = self.boxes.get_mut(k)
                {
                    b.b = a.n(1).clamp(0., 1e6) as i32;
                }
                return Ok(NA);
            }
            "linefill.new" => {} // The chart output model only contains the boundary lines.
            _ => return Err(format!("Unsupported drawing method {name}")),
        }
        Ok(Object(id))
    }
}

struct Vm<'a> {
    program: &'a Program,
    bars: &'a [Bar],
    symbol: &'a str,
    minutes: i64,
    closed: bool,
    i: usize,
    frames: Vec<Frame>,
    scope: usize,
    states: HashMap<Site, ta::State>,
    expressions: HashMap<Site, Vec<f64>>,
    plots: HashMap<Site, usize>,
    alerts: BTreeMap<Site, Vec<usize>>,
    arrays: Vec<Vec<Value>>,
    drawing: Drawings,
    broker: Option<Broker>,
    output: Output,
    // Charge expression evaluation and window scans separately from retained history.
    fuel: usize,
    deadline: std::time::Instant,
    checks: usize,
    cells: usize,
    depth: usize,
    breaking: bool,
    declared: bool,
}
impl Vm<'_> {
    fn bar_value(&self, key: &str, index: usize) -> Option<Value> {
        let b = self.bars[index];
        Some(Num(match key {
            "high" => b.h,
            "low" => b.l,
            "open" => b.o,
            "close" => b.c,
            "volume" => b.v,
            "hl2" => (b.h + b.l) / 2.,
            "hlc3" => (b.h + b.l + b.c) / 3.,
            "hlcc4" => (b.h + b.l + 2. * b.c) / 4.,
            "time_close" => (b.t as f64) + self.minutes as f64 * 60000.,
            "ohlc4" => (b.o + b.h + b.l + b.c) / 4.,
            "time" => b.t as f64,
            "bar_index" => index as f64,
            "ta.tr" => ta::tr(self.bars, index, false),
            _ => return None,
        }))
    }
    fn name(&self, key: &str) -> Result<Value> {
        if let Some(v) = self.frames[self.scope]
            .vars
            .get(key)
            .or_else(|| self.frames[0].vars.get(key))
        {
            return Ok(v.clone());
        }
        if let Some(v) = self.bar_value(key, self.i) {
            return Ok(v);
        }
        let last = self.i + 1 == self.bars.len();
        Ok(match key {
            "math.pi" => Num(std::f64::consts::PI),
            "math.e" => Num(std::f64::consts::E),
            "true" | "strategy.long" | "yloc.abovebar" => Num(1.),
            "false" | "display.none" => Num(0.),
            "na" => NA,
            "strategy.short" | "yloc.belowbar" => Num(-1.),
            "barstate.isfirst" => Value::flag(self.i == 0),
            "barstate.islast" => Value::flag(last),
            "barstate.isconfirmed" | "barstate.ishistory" => Value::flag(!last || self.closed),
            "barstate.isrealtime" => Value::flag(last && !self.closed),
            "timeframe.isintraday" | "timeframe.isminutes" => Value::flag(self.minutes < 1440),
            "timeframe.isdaily" => Value::flag(
                self.minutes >= 1440 && self.minutes % 1440 == 0 && self.minutes % 10080 != 0,
            ),
            "timeframe.isweekly" => Value::flag(self.minutes % 10080 == 0),
            "timeframe.isdwm" => Value::flag(self.minutes >= 1440),
            "timeframe.period" if self.minutes == 1440 => Value::text("D"),
            "timeframe.period" if self.minutes % 10080 == 0 => {
                Value::text(&format!("{}W", self.minutes / 10080))
            }
            "timeframe.period" if self.minutes % 1440 == 0 => {
                Value::text(&format!("{}D", self.minutes / 1440))
            }
            "timeframe.multiplier" if self.minutes % 10080 == 0 => {
                Num((self.minutes / 10080) as f64)
            }
            "timeframe.multiplier" if self.minutes % 1440 == 0 => Num((self.minutes / 1440) as f64),
            "timeframe.period" => Value::text(&self.minutes.to_string()),
            "timeframe.multiplier" => Num(self.minutes as f64),
            "syminfo.mintick" => Num(if self.bars[0].c.abs() < 10. {
                0.00001
            } else {
                0.01
            }),
            "syminfo.ticker" | "syminfo.tickerid" => Value::text(self.symbol),
            "strategy.position_size" => Num(self.broker.as_ref().map_or(0., Broker::size)),
            "strategy.position_avg_price" => {
                Num(self.broker.as_ref().map_or(f64::NAN, Broker::avg))
            }
            "strategy.equity" => Num(self
                .broker
                .as_ref()
                .map_or(f64::NAN, |b| b.equity(self.bars[self.i].c))),
            "strategy.percent_of_equity"
            | "strategy.fixed"
            | "strategy.cash"
            | "strategy.commission.percent"
            | "format.mintick" => Value::text(key),
            "color.green" => Num(0x4caf50ffu32 as f64),
            "color.red" => Num(0xff5252ffu32 as f64),
            "color.blue" => Num(0x2196f3ffu32 as f64),
            "color.orange" => Num(0xff9800ffu32 as f64),
            "color.gray" => Num(0x787b86ffu32 as f64),
            "color.white" => Num(0xffffffffu32 as f64),
            "color.black" => Num(255.),
            "color.yellow" => Num(0xffeb3bffu32 as f64),
            "format.volume" | "text.align_right" | "text.align_center" => NA,
            _ if [
                "size.",
                "line.style_",
                "label.style_",
                "plot.style_",
                "hline.style_",
            ]
            .iter()
            .any(|prefix| key.starts_with(prefix)) =>
            {
                NA
            }
            _ => return Err(format!("Unknown name {key}")),
        })
    }
    fn charge(&mut self, n: usize) -> Result<()> {
        self.checks += 1;
        if self.checks.is_multiple_of(4096) && std::time::Instant::now() > self.deadline {
            return Err("Script time limit exceeded".into());
        }
        self.fuel = self
            .fuel
            .checked_sub(n)
            .ok_or("Script work limit exceeded")?;
        Ok(())
    }
    fn reserve(&mut self, n: usize) -> Result<()> {
        self.cells = self
            .cells
            .checked_sub(n)
            .ok_or("Script storage limit exceeded")?;
        Ok(())
    }
    fn eval(&mut self, e: &Expr) -> Result<Value> {
        self.charge(1)?;
        if self.depth >= 64 {
            return Err("Expression or function nesting limit".into());
        }
        self.depth += 1;
        let v = self.eval_inner(e);
        self.depth -= 1;
        v
    }
    fn eval_inner(&mut self, e: &Expr) -> Result<Value> {
        match e {
            Expr::Literal(v) => Ok(v.clone()),
            Expr::Name(k) => self.name(k),
            Expr::SeriesAt(id, expr, offset) => {
                // Evaluate on every visit, including warm-up bars and offset zero.
                let Num(value) = self.eval(expr)? else {
                    return Err("Expected a numeric series".into());
                };
                let d = self.eval(offset)?.n();
                if !d.is_finite() || d < 0. || d.fract() != 0. {
                    return Err("Invalid history offset".into());
                }
                let site = (self.scope, *id);
                let len = self.expressions.get(&site).map_or(0, Vec::len);
                self.reserve(self.i + 1 - len)?;
                let series = self.expressions.entry(site).or_default();
                series.resize(self.i + 1, f64::NAN);
                series[self.i] = value;
                Ok(Num(self
                    .i
                    .checked_sub(d as usize)
                    .map_or(f64::NAN, |j| series[j])))
            }
            Expr::At(k, d) => {
                let d = self.eval(d)?.n();
                if !d.is_finite() || d < 0. || d.fract() != 0. {
                    return Err("Invalid history offset".into());
                }
                if d == 0. {
                    return self.name(k);
                }
                let Some(index) = self.i.checked_sub(d as usize) else {
                    return Ok(NA);
                };
                if let Some(v) = self.bar_value(k, index) {
                    return Ok(v);
                }
                let h = self.frames[self.scope]
                    .history
                    .get(k)
                    .or_else(|| self.frames[0].history.get(k));
                Ok(Num(h
                    .and_then(|v| v.get(index))
                    .copied()
                    .unwrap_or(f64::NAN)))
            }
            Expr::Unary(op, x) => {
                let v = self.eval(x)?;
                Ok(match op.as_str() {
                    "not" => Value::flag(!v.yes()),
                    "-" => Num(-v.n()),
                    _ => v,
                })
            }
            Expr::Binary(op, l, r) => {
                let lhs = self.eval(l)?;
                if op == "and" && !lhs.yes() {
                    return Ok(Num(0.));
                }
                if op == "or" && lhs.yes() {
                    return Ok(Num(1.));
                }
                binary(op, lhs, self.eval(r)?)
            }
            Expr::Choose(c, a, b) => {
                let yes = self.eval(c)?.yes();
                self.eval(if yes { a } else { b })
            }
            Expr::Tuple(es) => {
                let items = es
                    .iter()
                    .map(|x| self.eval(x))
                    .collect::<Result<Vec<_>>>()?;
                if items.iter().any(|x| matches!(x, Tuple(_))) {
                    return Err("Nested tuples are unsupported".into());
                }
                Ok(Tuple(items.into()))
            }
            Expr::Call(id, name, exprs) => {
                let mut args = Args(Vec::with_capacity(exprs.len() + 1));
                let mut method = name.as_str();
                if let Some((receiver, m)) = name.split_once('.')
                    && !m.contains('.')
                    && matches!(
                        self.frames[self.scope]
                            .vars
                            .get(receiver)
                            .or_else(|| self.frames[0].vars.get(receiver)),
                        Some(Array(_) | Object(_))
                    )
                {
                    args.0.push(("", self.name(receiver)?));
                    method = m;
                }
                for (key, x) in exprs {
                    args.0.push((key.as_str(), self.eval(x)?));
                }
                let site = (self.scope, *id);
                if let Some((params, body)) = self.program.functions.get(name) {
                    if args.0.len() != params.len() {
                        return Err(format!("Wrong argument count for {name}"));
                    }
                    let old = self.scope;
                    let index = self.frames.len();
                    let child = *self.frames[old].children.entry(*id).or_insert(index);
                    if child == index {
                        if index > 256 {
                            return Err("Too many function frames".into());
                        }
                        self.frames.push(Frame::default());
                    }
                    self.scope = child;
                    for (i, k) in params.iter().enumerate() {
                        self.set(k, args.param(k, i).clone());
                    }
                    let v = self.block(body);
                    self.scope = old;
                    return v;
                }
                let dynamic = exprs
                    .iter()
                    .any(|(k, e)| k == "color" && matches!(e, Expr::Choose(..)));
                self.call(site, method, args, dynamic)
            }
        }
    }
    fn set(&mut self, k: &str, v: Value) {
        let vars = &mut self.frames[self.scope].vars;
        if let Some(slot) = vars.get_mut(k) {
            *slot = v;
        } else {
            vars.insert(k.into(), v);
        }
    }
    fn block(&mut self, body: &Block) -> Result<Value> {
        let mut value = NA;
        for (line, s) in body {
            self.charge(1)?;
            value = self.execute(s).map_err(|e| format!("Line {line}: {e}"))?;
            if self.breaking {
                break;
            }
        }
        Ok(value)
    }
    fn execute(&mut self, s: &Stmt) -> Result<Value> {
        match s {
            Stmt::Eval(e) => self.eval(e),
            Stmt::If(cond, a, b) => {
                let yes = self.eval(cond)?.yes();
                self.block(if yes { a } else { b })
            }
            Stmt::For(k, a, b, body) => {
                let (a, b) = (self.eval(a)?.n() as i64, self.eval(b)?.n() as i64);
                if a.abs_diff(b) > 10000 {
                    return Err("Loop exceeds 10,001 iterations".into());
                }
                for j in 0..=a.abs_diff(b) as i64 {
                    self.set(k, Num(if a <= b { a + j } else { a - j } as f64));
                    self.block(body)?;
                    if self.breaking {
                        self.breaking = false;
                        break;
                    }
                }
                Ok(NA)
            }
            Stmt::Break => {
                self.breaking = true;
                Ok(NA)
            }
            Stmt::Switch(x, cases) => {
                let v = self.eval(x)?;
                for (k, y) in cases {
                    if let Some(k) = k
                        && self.eval(k)? != v
                    {
                        continue;
                    }
                    return self.eval(y);
                }
                Ok(NA)
            }
            Stmt::Assign(names, persist, op, x) => {
                if *persist && self.frames[self.scope].vars.contains_key(&names[0]) {
                    return self.name(&names[0]);
                }
                let val = self.eval(x)?;
                if names.len() > 1 {
                    let Tuple(v) = &val else {
                        return Err("Expected multiple results".into());
                    };
                    if v.len() != names.len() {
                        return Err("Mismatched tuple length".into());
                    }
                    for (k, x) in names.iter().zip(v.iter()) {
                        self.set(k, x.clone());
                    }
                } else {
                    let k = &names[0];
                    let v = match op.as_str() {
                        "=" => val,
                        ":=" => {
                            self.name(k)?;
                            val
                        }
                        "+=" | "-=" | "*=" | "/=" => binary(&op[..1], self.name(k)?, val)?,
                        _ => return Err("Invalid assignment".into()),
                    };
                    self.set(k, v.clone());
                    return Ok(v);
                }
                Ok(val)
            }
        }
    }
    fn call(&mut self, site: Site, name: &str, a: Args, dynamic: bool) -> Result<Value> {
        if a.0.is_empty()
            && !matches!(
                name,
                "array.new" | "strategy.close_all" | "timeframe.in_seconds"
            )
        {
            return Err(format!("Missing arguments to {name}"));
        }
        let (x, y) = (a.n(0), a.n(1));
        let b = self.bars[self.i];
        let v = match name {
            "indicator" | "strategy" | "study" => {
                if self.i == 0 {
                    if self.declared {
                        return Err("Multiple script declarations".into());
                    }
                    self.declared = true;
                    self.output.overlay = a.param("overlay", 2).yes();
                    for (i, k) in ["max_lines_count", "max_boxes_count", "max_labels_count"]
                        .iter()
                        .enumerate()
                    {
                        self.drawing.limits[i] = a.number(k, 50.).clamp(1., 500.) as usize;
                    }
                    if name == "strategy" {
                        self.broker = Some(Broker::new(&a)?);
                    }
                }
                NA
            }
            _ if name.starts_with("strategy.") => {
                self.broker
                    .as_mut()
                    .ok_or("Expected a strategy declaration")?
                    .order(name, &a)?;
                NA
            }
            "input" | "input.bool" | "input.float" | "input.int" | "input.color"
            | "input.source" | "input.string" | "input.timeframe" | "input.symbol"
            | "input.time" | "input.price" => a.param("defval", 0).clone(),
            "plot" => {
                if a.named("display").is_some_and(|v| v.n() == 0.) {
                    return Ok(NA);
                }
                let index = if let Some(&index) = self.plots.get(&site) {
                    index
                } else {
                    if self.plots.len() >= 64 {
                        return Err("Plot limit".into());
                    }
                    self.reserve(self.bars.len())?;
                    let index = self.output.plots.len();
                    let color = if dynamic {
                        0
                    } else {
                        a.param("color", 2).n() as u32
                    };
                    let offset = a.number("offset", 0.).clamp(-100000., 100000.) as i32;
                    self.output.plots.push(Plot {
                        values: vec![None; self.bars.len()],
                        offset,
                        color,
                    });
                    self.plots.insert(site, index);
                    index
                };
                let value = a.param("series", 0).n();
                self.output.plots[index].values[self.i] = value.is_finite().then_some(value);
                Num(index as f64)
            }
            "hline" => {
                if self.i == 0 && x.is_finite() {
                    self.reserve(1)?;
                    self.output.levels.push(x);
                }
                Num(x)
            }
            "alertcondition" => {
                if a.get(0).yes() {
                    self.reserve(1)?;
                    self.alerts.entry(site).or_default().push(self.i);
                }
                NA
            }
            "fill" => NA,
            "timeframe.in_seconds" | "timeframe.change" => {
                let tf = a.param("timeframe", 0).string();
                let seconds = if a.0.is_empty() || tf.is_empty() {
                    self.minutes
                        .checked_mul(60)
                        .filter(|n| *n > 0)
                        .ok_or("Invalid chart timeframe")?
                } else {
                    let (digits, unit) = match tf.as_bytes().last() {
                        Some(b'D') => (&tf[..tf.len() - 1], 86400),
                        Some(b'W') => (&tf[..tf.len() - 1], 604800),
                        Some(b'S') => (&tf[..tf.len() - 1], 1),
                        _ => (tf.as_str(), 60),
                    };
                    let n = if digits.is_empty() {
                        1
                    } else {
                        digits.parse::<i64>().map_err(|_| "Invalid timeframe")?
                    };
                    if !(1..=43200).contains(&n) {
                        return Err("Invalid timeframe multiplier".into());
                    }
                    n * unit
                };
                if name == "timeframe.in_seconds" {
                    Num(seconds as f64)
                } else {
                    // Unix epoch starts Thursday. Weekly anchors begin Monday UTC.
                    let offset = if tf.ends_with('W') { 3 * 86400 } else { 0 };
                    let bucket = |t: i64| (t / 1000 + offset) / seconds;
                    Value::flag(self.i == 0 || bucket(self.bars[self.i - 1].t) != bucket(b.t))
                }
            }
            "str.tostring" => {
                if a.get(1).string() == "format.mintick" {
                    let digits = if self.bars[0].c.abs() < 10. { 5 } else { 2 };
                    Value::text(&format!("{x:.digits$}"))
                } else {
                    Value::text(&a.get(0).string())
                }
            }
            "color.new" | "color.rgb" => {
                let rgb = if name == "color.new" {
                    (x as u32) & 0xffffff00
                } else {
                    (x as u8 as u32) << 24 | (y as u8 as u32) << 16 | (a.n(2) as u8 as u32) << 8
                };
                let transparency = if name == "color.new" { y } else { a.n(3) };
                let alpha = if transparency.is_finite() {
                    (255. * (100. - transparency.clamp(0., 100.)) / 100.).round() as u32
                } else {
                    255
                };
                Num((rgb | alpha) as f64)
            }
            "na" => Value::flag(!x.is_finite()),
            "nz" => {
                if x.is_finite() {
                    Num(x)
                } else if a.0.len() > 1 {
                    a.get(1).clone()
                } else {
                    Num(0.)
                }
            }
            "float" => Num(x),
            "int" => Num(x.trunc()),
            "bool" => Value::flag(a.get(0).yes()),
            "math.exp" => Num(x.exp()),
            "math.log10" => Num(x.log10()),
            "math.sin" => Num(x.sin()),
            "math.cos" => Num(x.cos()),
            "math.tan" => Num(x.tan()),
            "math.asin" => Num(x.asin()),
            "math.acos" => Num(x.acos()),
            "math.atan" => Num(x.atan()),
            "math.todegrees" => Num(x.to_degrees()),
            "math.toradians" => Num(x.to_radians()),
            "math.sqrt" => Num(x.sqrt()),
            "math.floor" => Num(x.floor()),
            "math.ceil" => Num(x.ceil()),
            "math.abs" => Num(x.abs()),
            "math.sign" => Num(if x == 0. { 0. } else { x.signum() }),
            "math.log" => Num(x.ln()),
            "math.pow" => Num(x.powf(y)),
            "math.round" => {
                let factor = 10f64.powi(if y.is_finite() {
                    y.clamp(-14., 14.) as i32
                } else {
                    0
                });
                Num((x * factor).round() / factor)
            }
            "math.avg" | "math.min" | "math.max" => {
                if a.0.iter().any(|(_, x)| !x.n().is_finite()) {
                    return Ok(NA);
                }
                let nums = a.0.iter().map(|(_, v)| v.n());
                Num(match name {
                    "math.avg" => nums.sum::<f64>() / a.0.len() as f64,
                    "math.min" => nums.fold(f64::INFINITY, f64::min),
                    _ => nums.fold(f64::NEG_INFINITY, f64::max),
                })
            }
            "array.new" => {
                if matches!(a.get(1), Tuple(_)) {
                    return Err("Cannot store a tuple in an array".into());
                }
                if self.arrays.len() >= 1024 {
                    return Err("Array limit".into());
                }
                let len = (x as usize).min(100001);
                if len > 100000 {
                    return Err("Array too large".into());
                }
                self.reserve(len * 3)?;
                self.arrays.push(vec![a.get(1).clone(); len]);
                Array(self.arrays.len() - 1)
            }
            "size" | "get" | "set" | "last" | "pop" | "push" => {
                let Array(id) = a.get(0) else {
                    return Err("Array required".into());
                };
                if matches!(name, "push" | "set") {
                    let value = a.get(if name == "push" { 1 } else { 2 });
                    self.reserve(match value {
                        Tuple(_) => return Err("Cannot store a tuple in an array".into()),
                        Text(s) => 3 + s.len() / 8,
                        _ => 3,
                    })?;
                }
                let items = &mut self.arrays[*id];
                let index = if y >= 0. { y as usize } else { usize::MAX };
                match name {
                    "size" => Num(items.len() as f64),
                    "get" => items.get(index).ok_or("Invalid index")?.clone(),
                    "set" => {
                        *items.get_mut(index).ok_or("Invalid index")? = a.get(2).clone();
                        NA
                    }
                    "last" => items.last().ok_or("Empty array")?.clone(),
                    "pop" => items.pop().ok_or("Empty array")?,
                    _ => {
                        if items.len() >= 100000 {
                            return Err("Array too large".into());
                        }
                        items.push(a.get(1).clone());
                        NA
                    }
                }
            }
            _ if name.starts_with("ta.") || matches!(name, "math.sum" | "fixnan") => {
                self.reserve(3)?;
                let state = self.states.entry(site).or_default();
                return state.update(name, &a, self.bars, self.i, &mut self.fuel);
            }
            _ if name.starts_with("line.")
                || name.starts_with("linefill.")
                || name.starts_with("box.")
                || name.starts_with("label.")
                || matches!(name, "set_xy2" | "delete" | "set_right") =>
            {
                return self.drawing.object(name, &a, &self.bars[..=self.i]);
            }
            _ => return Err(format!("Unsupported function {name}")),
        };
        Ok(v)
    }
    fn record(&mut self) -> Result<()> {
        self.charge(self.frames.len() * self.program.histories.len())?;
        for frame in &mut self.frames {
            for key in &self.program.histories {
                if let Some(value) = frame.vars.get(key) {
                    let hist = frame.history.entry(key.clone()).or_default();
                    self.cells = self
                        .cells
                        .checked_sub(self.i + 1 - hist.len())
                        .ok_or("History storage limit")?;
                    hist.resize(self.i, f64::NAN);
                    hist.push(value.n());
                }
            }
        }
        Ok(())
    }
}
pub fn execute(
    program: &Program,
    bars: &[Bar],
    symbol: &str,
    minutes: i64,
    closed: bool,
) -> Result<Output> {
    let mut vm = Vm {
        program,
        bars,
        symbol,
        minutes,
        closed,
        i: 0,
        frames: vec![Frame::default()],
        scope: 0,
        states: HashMap::new(),
        expressions: HashMap::new(),
        plots: HashMap::new(),
        alerts: BTreeMap::new(),
        arrays: vec![],
        drawing: Drawings::default(),
        broker: None,
        output: Output::default(),
        fuel: 100_000_000,
        deadline: std::time::Instant::now() + std::time::Duration::from_secs(10),
        checks: 0,
        cells: 8_000_000,
        depth: 0,
        breaking: false,
        declared: false,
    };
    for (i, b) in bars.iter().enumerate() {
        vm.i = i;
        if let Some(s) = &mut vm.broker {
            s.before(i, *b, &mut vm.output.trades);
        }
        vm.block(&program.body)
            .map_err(|e| format!("Bar {i}, {e}"))?;
        if !vm.declared {
            return Err("Expected indicator() or strategy()".into());
        }
        if vm.breaking {
            return Err("break outside loop".into());
        }
        vm.record()?;
        if let Some(s) = &vm.broker {
            vm.output.curve.push(s.equity(b.c));
        }
    }
    vm.output.alerts = vm.alerts.into_values().flatten().collect();
    vm.output.segments = vm
        .drawing
        .lines
        .into_values()
        .chain(vm.drawing.boxes.into_values())
        .collect();
    vm.output.labels = vm.drawing.labels.into_values().collect();
    Ok(vm.output)
}
