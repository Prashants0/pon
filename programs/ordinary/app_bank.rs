//! A bank with accounts, transfers that roll back, and errors with sources.
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;
use std::num::ParseIntError;
use std::ops::{AddAssign, Neg, SubAssign};
use std::str::FromStr;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Money(i64);
impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = format!("{}.{:02}", self.0.unsigned_abs() / 100, self.0.unsigned_abs() % 100);
        f.pad_integral(self.0 >= 0, "", &s)
    }
}
impl fmt::Debug for Money { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "Money({self})") } }
impl AddAssign for Money { fn add_assign(&mut self, o: Self) { self.0 += o.0 } }
impl SubAssign for Money { fn sub_assign(&mut self, o: Self) { self.0 -= o.0 } }
impl Neg for Money { type Output = Money; fn neg(self) -> Money { Money(-self.0) } }
impl std::iter::Sum for Money { fn sum<I: Iterator<Item = Money>>(it: I) -> Money { Money(it.map(|m| m.0).sum()) } }
impl<'a> std::iter::Sum<&'a Money> for Money { fn sum<I: Iterator<Item = &'a Money>>(it: I) -> Money { it.copied().sum() } }
impl FromStr for Money {
    type Err = ParseIntError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (whole, part) = s.split_once('.').unwrap_or((s, "0"));
        let cents = match part.len() { 1 => part.parse::<i64>()? * 10, _ => part.get(..2).unwrap_or(part).parse()? };
        Ok(Money(whole.parse::<i64>()? * 100 + cents))
    }
}

#[derive(Debug)]
pub enum BankError { NoAccount(u32), Funds { need: Money, have: Money }, Frozen(u32), Amount(ParseIntError), Command(String), Line { line: usize, source: Box<BankError> } }
impl fmt::Display for BankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BankError::NoAccount(id) => write!(f, "account {id} does not exist"),
            BankError::Funds { need, have } => write!(f, "{need} needed, only {have} there"),
            BankError::Frozen(id) => write!(f, "account {id} is frozen"),
            BankError::Amount(_) => write!(f, "not an amount"),
            BankError::Command(c) => write!(f, "cannot read command {c:?}"),
            BankError::Line { line, .. } => write!(f, "in line {line}"),
        }
    }
}
impl Error for BankError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self { BankError::Amount(e) => Some(e), BankError::Line { source, .. } => Some(source.as_ref()), _ => None }
    }
}
impl From<ParseIntError> for BankError { fn from(e: ParseIntError) -> Self { Self::Amount(e) } }

#[derive(Debug, Default)]
struct Account { owner: String, balance: Money, frozen: bool, moves: Vec<Money> }
impl Account {
    fn change(&mut self, by: Money) { self.balance += by; self.moves.push(by); }
}

#[derive(Default)]
pub struct Bank { accounts: BTreeMap<u32, Account>, next: u32 }
impl Bank {
    pub fn open(&mut self, owner: &str, first: Money) -> u32 {
        self.next += 1;
        self.accounts.insert(self.next, Account { owner: owner.to_string(), balance: first, moves: vec![first], ..Default::default() });
        self.next
    }
    fn active(&mut self, id: u32) -> Result<&mut Account, BankError> {
        match self.accounts.get_mut(&id) { None => Err(BankError::NoAccount(id)), Some(a) if a.frozen => Err(BankError::Frozen(id)), Some(a) => Ok(a) }
    }
    pub fn withdraw(&mut self, id: u32, amount: Money) -> Result<Money, BankError> {
        let a = self.active(id)?;
        if a.balance < amount { return Err(BankError::Funds { need: amount, have: a.balance }) }
        a.change(-amount);
        Ok(a.balance)
    }
    pub fn deposit(&mut self, id: u32, amount: Money) -> Result<Money, BankError> { self.active(id).map(|a| { a.change(amount); a.balance }) }
    pub fn transfer(&mut self, from: u32, to: u32, amount: Money) -> Result<(), BankError> {
        self.withdraw(from, amount)?;
        self.deposit(to, amount).map(drop).inspect_err(|_| {
            let a = self.accounts.get_mut(&from).unwrap();
            a.balance += amount;
            a.moves.pop();
        })
    }
    fn command(&mut self, line: &str) -> Result<String, BankError> {
        let words: Vec<&str> = line.split_whitespace().collect();
        Ok(match words.as_slice() {
            ["open", owner, first] => format!("opened {}", self.open(owner, first.parse()?)),
            ["out", id, amount] => format!("{} left", self.withdraw(id.parse()?, amount.parse()?)?),
            ["move", from, to, amount] => { self.transfer(from.parse()?, to.parse()?, amount.parse()?)?; "moved".to_owned() }
            ["freeze", id] => { self.active(id.parse()?)?.frozen = true; format!("froze {id}") }
            _ => return Err(BankError::Command(line.to_string())),
        })
    }
    pub fn run(&mut self, script: &str) -> impl Iterator<Item = Result<String, BankError>> {
        script.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(i, l)| self.command(l).map_err(|e| BankError::Line { line: i + 1, source: Box::new(e) })).collect::<Vec<_>>().into_iter()
    }
    pub fn total(&self) -> Money { self.accounts.values().map(|a| a.balance).sum() }
}

fn chain(e: &dyn Error) -> String {
    let mut text = e.to_string();
    let mut at = e.source();
    while let Some(s) = at { text.push_str(": "); text.push_str(&s.to_string()); at = s.source(); }
    text
}

fn main() {
    let mut bank = Bank::default();
    let script = "open Ann 100.5\nopen Bob 20\nmove 1 2 50.25\n\nout 2 100\nout 9 1\nmove 1 7 10\nfreeze 2\nmove 1 2 5\nout 1 x\ndance\nout 1 0.25";
    let mut failed: HashMap<bool, usize> = HashMap::new();
    for r in bank.run(script) {
        *failed.entry(r.is_err()).or_default() += 1;
        match r { Ok(m) => println!("ok    {m}"), Err(e) => println!("error {}", chain(&e)) }
    }
    println!("{} fine, {} failed", failed[&false], failed[&true]);
    for (id, a) in &bank.accounts {
        println!("{id} {:<5}|{:>10}|{:+}|{:08}| {:?} {}", a.owner, a.balance, a.balance, a.balance, a.moves, a.moves.iter().sum::<Money>() == a.balance);
    }
    println!("total {}", bank.total());
}
