//! Quick sums: + - * / % and brackets.

/// The answer, or nothing when the text is not a sum.
pub fn sum(text: &str) -> Option<f64> {
    let t: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let digits = t.iter().any(|c| c.is_ascii_digit());
    let signs = t.iter().skip(1).any(|c| "+-*/%".contains(*c));
    if !digits || !signs || t.iter().any(|c| !"0123456789.+-*/%()".contains(*c)) {
        return None;
    }
    let mut p = Parser { t, i: 0, depth: 0 };
    let v = p.add()?;
    (p.i == p.t.len() && v.is_finite()).then(|| (v * 1e6).round() / 1e6)
}

/// 15300 as 15,300
pub fn show(v: f64) -> String {
    let s = format!("{}", v.abs());
    let (whole, rest) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(r) = rest {
        out.push('.');
        out.push_str(r);
    }
    if v < 0.0 {
        out.insert(0, '-');
    }
    out
}

struct Parser {
    t: Vec<char>,
    i: usize,
    depth: u32,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }
    fn add(&mut self) -> Option<f64> {
        let mut v = self.mul()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let b = self.mul()?;
            v = if c == '+' { v + b } else { v - b };
        }
        Some(v)
    }
    fn mul(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        while let Some(c @ ('*' | '/' | '%')) = self.peek() {
            self.i += 1;
            let b = self.atom()?;
            v = match c {
                '*' => v * b,
                '/' => v / b,
                _ => v % b,
            };
        }
        Some(v)
    }
    fn atom(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 200 {
            return None;
        }
        let r = match self.peek()? {
            '-' => {
                self.i += 1;
                self.atom().map(|v| -v)
            }
            '(' => {
                self.i += 1;
                let v = self.add()?;
                if self.peek() == Some(')') {
                    self.i += 1;
                }
                Some(v)
            }
            _ => {
                let from = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                    self.i += 1;
                }
                self.t[from..self.i].iter().collect::<String>().parse().ok()
            }
        };
        self.depth -= 1;
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums() {
        assert_eq!(sum("1250*12+300"), Some(15300.0));
        assert_eq!(sum("(2+3)*4/8"), Some(2.5));
        assert_eq!(sum("-4 - -6"), Some(2.0));
        assert_eq!(sum("10 % 4"), Some(2.0));
        assert_eq!(sum("5/0"), None);
        assert_eq!(sum("2+"), None);
        assert_eq!(sum("2027"), None);
        assert_eq!(sum("-5"), None);
        assert_eq!(sum("notepad"), None);
        assert_eq!(sum(&"(".repeat(5000)), None);
        assert_eq!(sum(&("1+".to_string() + &"(".repeat(5000))), None);
    }
    #[test]
    fn shown() {
        assert_eq!(show(15300.0), "15,300");
        assert_eq!(show(-1234567.25), "-1,234,567.25");
        assert_eq!(show(100.0), "100");
    }
}
