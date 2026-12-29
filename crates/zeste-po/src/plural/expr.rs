//! A `Plural-Forms` expression: C's integers over `n`, with `! * / % + -
//! < <= > >= == != && || ?:` and parentheses, read by precedence
//! climbing.

/// An expression of the count `n`.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// The count.
    N,
    /// A number.
    Number(u64),
    /// `!e`.
    Not(Box<Expr>),
    /// `a op b`: `|| && == != < <= > >= + - * / %`.
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `c ? a : b`.
    If(Box<Expr>, Box<Expr>, Box<Expr>),
}

/// The binary operators, by precedence, the loosest first.
const BINARY: &[&[&str]] = &[
    &["||"],
    &["&&"],
    &["==", "!="],
    &["<=", ">=", "<", ">"],
    &["+", "-"],
    &["*", "/", "%"],
];

impl Expr {
    /// The expression of `text`, or what is wrong with it.
    pub fn parse(text: &str) -> Result<Expr, String> {
        let tokens = tokens(text)?;
        let mut reader = Reader { tokens, at: 0 };
        let expr = reader.ternary()?;
        match reader.peek() {
            None => Ok(expr),
            Some(token) => Err(format!("`{token}` was not expected in `{}`", text.trim())),
        }
    }

    /// Its value for a count, as C computes it (a comparison is `1` or
    /// `0`; a division by zero is `0` here, where C stops).
    pub fn eval(&self, n: u64) -> u64 {
        match self {
            Expr::N => n,
            Expr::Number(value) => *value,
            Expr::Not(e) => u64::from(e.eval(n) == 0),
            Expr::If(c, a, b) => match c.eval(n) {
                0 => b.eval(n),
                _ => a.eval(n),
            },
            Expr::Binary(op, a, b) => binary(op, a.eval(n), b.eval(n)),
        }
    }
}

/// `a op b`.
fn binary(op: &str, a: u64, b: u64) -> u64 {
    match op {
        "||" => u64::from(a != 0 || b != 0),
        "&&" => u64::from(a != 0 && b != 0),
        "==" => u64::from(a == b),
        "!=" => u64::from(a != b),
        "<" => u64::from(a < b),
        "<=" => u64::from(a <= b),
        ">" => u64::from(a > b),
        ">=" => u64::from(a >= b),
        "+" => a.wrapping_add(b),
        "-" => a.wrapping_sub(b),
        "*" => a.wrapping_mul(b),
        "/" => a.checked_div(b).unwrap_or(0),
        _ => a.checked_rem(b).unwrap_or(0),
    }
}

/// The expression's tokens: `n`, numbers, operators, parentheses.
fn tokens(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c.is_ascii_digit() {
            let mut number = String::new();
            while let Some(&d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                number.push(d);
                chars.next();
            }
            out.push(number);
        } else {
            chars.next();
            let pair: String = [c, chars.peek().copied().unwrap_or(' ')].iter().collect();
            if ["||", "&&", "==", "!=", "<=", ">="].contains(&pair.as_str()) {
                chars.next();
                out.push(pair);
            } else if "n!*/%+-<>?:()".contains(c) {
                out.push(c.to_string());
            } else {
                return Err(format!("`{c}` is not part of a plural expression"));
            }
        }
    }
    Ok(out)
}

/// The tokens being read.
struct Reader {
    tokens: Vec<String>,
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.at).map(String::as_str)
    }

    fn next(&mut self) -> Option<String> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        match self.next() {
            Some(t) if t == token => Ok(()),
            Some(t) => Err(format!("`{token}` was expected, not `{t}`")),
            None => Err(format!("`{token}` was expected, and the expression ends")),
        }
    }

    /// `c ? a : b`, or a binary expression.
    fn ternary(&mut self) -> Result<Expr, String> {
        let condition = self.binary(0)?;
        if self.peek() != Some("?") {
            return Ok(condition);
        }
        self.next();
        let yes = self.ternary()?;
        self.expect(":")?;
        let no = self.ternary()?;
        Ok(Expr::If(Box::new(condition), Box::new(yes), Box::new(no)))
    }

    /// The operators of `BINARY[level]` and tighter, left to right.
    fn binary(&mut self, level: usize) -> Result<Expr, String> {
        let Some(operators) = BINARY.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(op) = operators.iter().find(|op| self.peek() == Some(**op)) {
            self.next();
            let right = self.binary(level + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// `!e`, `n`, a number, `(e)`.
    fn unary(&mut self) -> Result<Expr, String> {
        match self.next().as_deref() {
            Some("!") => Ok(Expr::Not(Box::new(self.unary()?))),
            Some("n") => Ok(Expr::N),
            Some("(") => {
                let inner = self.ternary()?;
                self.expect(")")?;
                Ok(inner)
            }
            Some(number) if number.bytes().all(|b| b.is_ascii_digit()) => number
                .parse()
                .map(Expr::Number)
                .map_err(|_| format!("`{number}` is too large")),
            Some(other) => Err(format!("`{other}` was not expected")),
            None => Err("the expression ends too soon".to_owned()),
        }
    }
}
