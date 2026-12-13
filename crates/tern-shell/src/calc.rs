//! The search box's calculator: arithmetic typed into Super search, answered as you type.
//!
//! `+ - * / ^` (also `× ÷ ** −`), brackets, `%` (a percent: `200 * 15%` is 30), `!`, implied
//! multiplication (`2pi`, `3(4 + 5)`), the constants `pi`/`π`, `e` and `tau`, and the functions
//! `sqrt cbrt abs exp ln log log2 sin cos tan asin acos atan sinh cosh tanh floor ceil round`
//! (angles in radians). A leading `=` is allowed. Only an expression that does something counts:
//! a bare number or word is left to the other searches.

/// The value of `input`, if it's an expression worth answering.
pub fn eval(input: &str) -> Option<f64> {
    let s = input.trim();
    let s = s.strip_prefix('=').unwrap_or(s).trim();
    let toks = lex(s)?;
    // a lone number or constant isn't a sum; something has to be worked out
    let worked = toks.len() > 1 || toks.iter().any(|t| matches!(t, Tok::Op(_) | Tok::Func(_) | Tok::Open));
    if !worked {
        return None;
    }
    let mut p = Parser { toks, at: 0 };
    let v = p.sum()?;
    (p.at == p.toks.len() && v.is_finite()).then_some(v)
}

/// `v` for reading: at most 12 significant digits (so 0.1 + 0.2 is 0.3), thousands grouped.
pub fn display(v: f64) -> String {
    let plain = plain(v);
    if plain.contains('e') {
        return plain;
    }
    let (neg, digits) = match plain.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, plain.as_str()),
    };
    let (int, frac) = digits.split_once('.').map_or((digits, None), |(i, f)| (i, Some(f)));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{}{}{}", if neg { "-" } else { "" }, grouped, frac.map(|f| format!(".{f}")).unwrap_or_default())
}

/// `v` for copying: like [`display`] without the grouping.
pub fn plain(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let mag = v.abs();
    if !(1e-9..1e15).contains(&mag) {
        let s = format!("{v:.11e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        return format!("{}e{e}", trim_zeros(m));
    }
    // digits before the point, or minus the zeros after it (0.003 has -2)
    let before = mag.log10().floor() as i32 + 1;
    let prec = (12 - before).max(0) as usize;
    let s = trim_zeros(&format!("{v:.prec$}"));
    if s == "-0" { "0".into() } else { s }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() }
}

#[derive(Debug, Clone, Copy)]
enum Tok {
    Num(f64),
    Op(char),
    Func(fn(f64) -> f64),
    Open,
    Close,
}

fn func(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "sqrt" => f64::sqrt,
        "cbrt" => f64::cbrt,
        "abs" => f64::abs,
        "exp" => f64::exp,
        "ln" => f64::ln,
        "log" => f64::log10,
        "log2" => f64::log2,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "asin" => f64::asin,
        "acos" => f64::acos,
        "atan" => f64::atan,
        "sinh" => f64::sinh,
        "cosh" => f64::cosh,
        "tanh" => f64::tanh,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        "round" => f64::round,
        _ => return None,
    })
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() || c == '_' {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.' || cs[i] == '_') {
                i += 1;
            }
            // 1e6, 2.5E-3
            if i + 1 < cs.len() && matches!(cs[i], 'e' | 'E') {
                let mut j = i + 1;
                if matches!(cs[j], '+' | '-') {
                    j += 1;
                }
                if j < cs.len() && cs[j].is_ascii_digit() {
                    while j < cs.len() && cs[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            let text: String = cs[start..i].iter().filter(|c| **c != '_').collect();
            out.push(Tok::Num(text.parse().ok()?));
        } else if c.is_alphabetic() {
            let start = i;
            while i < cs.len() && (cs[i].is_alphanumeric()) {
                i += 1;
            }
            let word: String = cs[start..i].iter().collect::<String>().to_lowercase();
            out.push(match word.as_str() {
                "pi" | "π" => Tok::Num(std::f64::consts::PI),
                "tau" | "τ" => Tok::Num(std::f64::consts::TAU),
                "e" => Tok::Num(std::f64::consts::E),
                w => Tok::Func(func(w)?),
            });
        } else {
            out.push(match c {
                '+' => Tok::Op('+'),
                '-' | '−' => Tok::Op('-'),
                '*' if cs.get(i + 1) == Some(&'*') => {
                    i += 1;
                    Tok::Op('^')
                }
                '*' | '×' | '·' => Tok::Op('*'),
                '/' | '÷' => Tok::Op('/'),
                '^' => Tok::Op('^'),
                '%' => Tok::Op('%'),
                '!' => Tok::Op('!'),
                '(' => Tok::Open,
                ')' => Tok::Close,
                _ => return None,
            });
            i += 1;
        }
    }
    Some(out)
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<Tok> {
        self.toks.get(self.at).copied()
    }

    fn eat(&mut self, t: Tok) -> bool {
        let hit = match (self.peek(), t) {
            (Some(Tok::Op(a)), Tok::Op(b)) => a == b,
            (Some(Tok::Open), Tok::Open) | (Some(Tok::Close), Tok::Close) => true,
            _ => false,
        };
        if hit {
            self.at += 1;
        }
        hit
    }

    // sum := product (('+' | '-') product)*
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.eat(Tok::Op('+')) {
                v += self.product()?;
            } else if self.eat(Tok::Op('-')) {
                v -= self.product()?;
            } else {
                return Some(v);
            }
        }
    }

    // product := unary (('*' | '/') unary | implied unary)*
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat(Tok::Op('*')) {
                v *= self.unary()?;
            } else if self.eat(Tok::Op('/')) {
                v /= self.unary()?;
            } else if matches!(self.peek(), Some(Tok::Num(_) | Tok::Func(_) | Tok::Open)) {
                // 2pi, 3(4 + 5), 2 sqrt 9
                v *= self.unary()?;
            } else {
                return Some(v);
            }
        }
    }

    // unary := ('-' | '+') unary | power
    fn unary(&mut self) -> Option<f64> {
        if self.eat(Tok::Op('-')) {
            return Some(-self.unary()?);
        }
        if self.eat(Tok::Op('+')) {
            return self.unary();
        }
        self.power()
    }

    // power := postfix ('^' unary)?   (right-associative; -2^2 is -4, 2^-1 is 0.5)
    fn power(&mut self) -> Option<f64> {
        let base = self.postfix()?;
        if self.eat(Tok::Op('^')) {
            return Some(base.powf(self.unary()?));
        }
        Some(base)
    }

    // postfix := atom ('%' | '!')*
    fn postfix(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        loop {
            if self.eat(Tok::Op('%')) {
                v /= 100.0;
            } else if self.eat(Tok::Op('!')) {
                if v < 0.0 || v.fract() != 0.0 || v > 170.0 {
                    return None;
                }
                v = (1..=v as u64).fold(1.0, |a, n| a * n as f64);
            } else {
                return Some(v);
            }
        }
    }

    // atom := number | '(' sum ')' | func atom-ish
    fn atom(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Num(n) => {
                self.at += 1;
                Some(n)
            }
            Tok::Open => {
                self.at += 1;
                let v = self.sum()?;
                // a missing last bracket is forgiven: "sqrt(2" while typing
                if !self.eat(Tok::Close) && self.at != self.toks.len() {
                    return None;
                }
                Some(v)
            }
            Tok::Func(f) => {
                self.at += 1;
                // sqrt 16, sin(pi/2), sqrt -1 (NaN, so no answer)
                Some(f(self.unary()?))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(s: &str) -> Option<String> {
        eval(s).map(display)
    }

    #[test]
    fn arithmetic() {
        assert_eq!(ev("2+2").as_deref(), Some("4"));
        assert_eq!(ev("0.1 + 0.2").as_deref(), Some("0.3"));
        assert_eq!(ev("2 + 3 * 4").as_deref(), Some("14"));
        assert_eq!(ev("(2 + 3) * 4").as_deref(), Some("20"));
        assert_eq!(ev("10 / 4").as_deref(), Some("2.5"));
        assert_eq!(ev("7 × 6 ÷ 2").as_deref(), Some("21"));
        assert_eq!(ev("2^10").as_deref(), Some("1,024"));
        assert_eq!(ev("2**3**2").as_deref(), Some("512"));
        assert_eq!(ev("-2^2").as_deref(), Some("-4"));
        assert_eq!(ev("2^-1").as_deref(), Some("0.5"));
        assert_eq!(ev("= 1e6 * 3").as_deref(), Some("3,000,000"));
        assert_eq!(ev("1/3").as_deref(), Some("0.333333333333"));
        assert_eq!(ev("-5 - -3").as_deref(), Some("-2"));
        assert_eq!(ev("1_000 * 2").as_deref(), Some("2,000"));
    }

    #[test]
    fn extras() {
        assert_eq!(ev("200 * 15%").as_deref(), Some("30"));
        assert_eq!(ev("5!").as_deref(), Some("120"));
        assert_eq!(ev("2pi").as_deref(), Some("6.28318530718"));
        assert_eq!(ev("3(4+5)").as_deref(), Some("27"));
        assert_eq!(ev("sqrt(16)").as_deref(), Some("4"));
        assert_eq!(ev("sqrt 2 * sqrt 2").as_deref(), Some("2"));
        assert_eq!(ev("sin(pi/2)").as_deref(), Some("1"));
        assert_eq!(ev("log(1000)").as_deref(), Some("3"));
        assert_eq!(ev("sqrt(2").as_deref(), Some("1.41421356237"));
        assert_eq!(ev("2^64").as_deref(), Some("1.84467440737e19"));
    }

    #[test]
    fn not_sums() {
        for s in ["", "5", "pi", "e", "firefox", "2 +", "1/0", "sqrt(-1)", "(1+2))", "zen browser", "e2e", "3.5.1", "+"] {
            assert_eq!(eval(s), None, "{s}");
        }
    }
}
