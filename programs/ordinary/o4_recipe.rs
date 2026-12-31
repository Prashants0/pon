// Scaling recipes: amounts as exact fractions, read from text like "1 1/2 cup flour", with unit changes.
use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Div, Mul};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Frac {
    num: i64,
    den: i64,
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

impl Frac {
    fn new(num: i64, den: i64) -> Frac {
        assert!(den != 0, "a fraction over zero");
        let g = gcd(num, den).max(1) * den.signum();
        Frac { num: num / g, den: den / g }
    }
    fn whole(n: i64) -> Frac {
        Frac { num: n, den: 1 }
    }
    /// The nearest fraction with one of the given denominators, as cooks measure.
    fn rounded_to(self, dens: &[i64]) -> Frac {
        dens.iter().map(|&d| Frac::new((self.num * d * 2 + self.den) / (self.den * 2), d)).min_by(|a, b| {
            let (da, db) = ((*a + self * Frac::whole(-1)).abs(), (*b + self * Frac::whole(-1)).abs());
            da.cmp(&db).then(a.den.cmp(&b.den))
        }).unwrap_or(self)
    }
    fn abs(self) -> Frac {
        Frac { num: self.num.abs(), den: self.den }
    }
}

impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        Frac::new(self.num * o.den + o.num * self.den, self.den * o.den)
    }
}
impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        Frac::new(self.num * o.num, self.den * o.den)
    }
}
impl Div for Frac {
    type Output = Frac;
    fn div(self, o: Frac) -> Frac {
        Frac::new(self.num * o.den, self.den * o.num)
    }
}
impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Frac) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Frac {
    fn cmp(&self, o: &Frac) -> Ordering {
        (self.num * o.den).cmp(&(o.num * self.den))
    }
}

impl fmt::Display for Frac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (whole, rest) = (self.num / self.den, self.num % self.den);
        let text = match (whole, rest) {
            (w, 0) => w.to_string(),
            (0, r) => format!("{r}/{}", self.den),
            (w, r) => format!("{w} {}/{}", r.abs(), self.den),
        };
        f.pad(&text)
    }
}

#[derive(Debug, PartialEq)]
enum ParseError {
    Empty,
    BadNumber(String),
    ZeroDenominator,
    NoIngredient,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => f.write_str("nothing written"),
            ParseError::BadNumber(s) => write!(f, "`{s}` is not an amount"),
            ParseError::ZeroDenominator => f.write_str("a fraction over zero"),
            ParseError::NoIngredient => f.write_str("the ingredient is missing"),
        }
    }
}

impl FromStr for Frac {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Frac, ParseError> {
        let bad = || ParseError::BadNumber(s.to_string());
        if let Some((n, d)) = s.split_once('/') {
            let (n, d): (i64, i64) = (n.parse().map_err(|_| bad())?, d.parse().map_err(|_| bad())?);
            if d == 0 { Err(ParseError::ZeroDenominator) } else { Ok(Frac::new(n, d)) }
        } else if let Some((w, f)) = s.split_once('.') {
            let scale = 10i64.checked_pow(f.len() as u32).ok_or_else(bad)?;
            let (w, f): (i64, i64) = (w.parse().map_err(|_| bad())?, f.parse().map_err(|_| bad())?);
            Ok(Frac::new(w * scale + f, scale))
        } else {
            s.parse().map(Frac::whole).map_err(|_| bad())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Tsp,
    Tbsp,
    Cup,
    Gram,
    Kilo,
    Piece,
}

impl Unit {
    const ALL: [(&'static str, Unit); 9] = [("tsp", Unit::Tsp), ("tbsp", Unit::Tbsp), ("cup", Unit::Cup), ("cups", Unit::Cup), ("g", Unit::Gram), ("kg", Unit::Kilo), ("x", Unit::Piece), ("pc", Unit::Piece), ("pcs", Unit::Piece)];
    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, u)| *u == self).map_or("?", |(n, _)| n)
    }
    /// How many of the smallest unit of the same kind, and that kind's larger units from large to small.
    fn ladder(self) -> &'static [(Unit, i64)] {
        match self {
            Unit::Tsp | Unit::Tbsp | Unit::Cup => &[(Unit::Cup, 48), (Unit::Tbsp, 3), (Unit::Tsp, 1)],
            Unit::Gram | Unit::Kilo => &[(Unit::Kilo, 1000), (Unit::Gram, 1)],
            Unit::Piece => &[(Unit::Piece, 1)],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    amount: Frac,
    unit: Unit,
    what: String,
}

impl FromStr for Line {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Line, ParseError> {
        let mut words = s.split_whitespace().peekable();
        let mut amount: Frac = words.next().ok_or(ParseError::Empty)?.parse()?;
        if let Some(more) = words.peek().and_then(|w| if w.contains('/') { w.parse::<Frac>().ok() } else { None }) {
            amount = amount + more;
            words.next();
        }
        let unit = words.peek().and_then(|w| Unit::ALL.iter().find(|(n, _)| n == w)).map(|(_, u)| *u);
        if unit.is_some() {
            words.next();
        }
        let what = words.collect::<Vec<_>>().join(" ");
        if what.is_empty() {
            return Err(ParseError::NoIngredient);
        }
        Ok(Line { amount, unit: unit.unwrap_or(Unit::Piece), what })
    }
}

impl Line {
    fn scaled(&self, by: Frac) -> Line {
        let ladder = self.unit.ladder();
        let own = ladder.iter().find(|(u, _)| *u == self.unit).map_or(1, |(_, n)| *n);
        let smallest = self.amount * by * Frac::whole(own);
        let (unit, size) = ladder.iter().copied().find(|&(_, size)| smallest >= Frac::whole(size)).unwrap_or(ladder[ladder.len() - 1]);
        Line { amount: smallest / Frac::whole(size), unit, what: self.what.clone() }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = if self.unit == Unit::Gram { self.amount.rounded_to(&[1]) } else { self.amount.rounded_to(&[1, 2, 3, 4, 8]) };
        let about = if shown == self.amount { " " } else { "~" };
        write!(f, "{about}{shown:>6} {:<4} {}", if self.unit == Unit::Piece { "" } else { self.unit.name() }, self.what)
    }
}

fn main() {
    let text = "2 1/4 cups flour\n1 tsp baking soda\n0.5 tsp salt\n225 g butter\n3/4 cup sugar\n2 eggs\n1 1/2 tbsp vanilla\n350 g chocolate chips\n1/3 cup milk";
    let recipe: Vec<Line> = text.lines().map(|l| l.parse()).collect::<Result<_, _>>().expect("the recipe is right");
    for by in [Frac::whole(1), Frac::new(1, 2), Frac::whole(3), Frac::new(2, 3), Frac::new(10, 1)] {
        println!("--- times {by} ---");
        for line in &recipe {
            println!("{}", line.scaled(by));
        }
    }
    for bad in ["", "two eggs", "1/0 cup air", "3 cups", "1.x g salt", "1 /2 cup water", "1/2/3 cup milk"] {
        println!("{bad:?}: {}", bad.parse::<Line>().map_or_else(|e| format!("error: {e}"), |l| format!("{l:?}")));
    }
    let fracs: Vec<Frac> = ["1/2", "0.125", "3", "-7/4", "6/8", "10/4", "0.3333"].iter().map(|s| s.parse().unwrap()).collect();
    println!("{}", fracs.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" | "));
    println!("sum {} product {} max {} min {}", fracs.iter().fold(Frac::whole(0), |a, &b| a + b), fracs.iter().fold(Frac::whole(1), |a, &b| a * b), fracs.iter().max().unwrap(), fracs.iter().min().unwrap());
    println!("{:?}", fracs.iter().map(|f| f.rounded_to(&[1, 2, 4]).to_string()).collect::<Vec<_>>());
    println!("[{:>8}] [{:<8}] [{:^8}]", Frac::new(7, 3), Frac::new(-1, 2), Frac::new(4, 2));
}
