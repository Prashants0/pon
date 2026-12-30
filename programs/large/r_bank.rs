//! A bank with double entry bookkeeping, an append-only journal and recovery from its text.

use std::collections::{BTreeMap, HashMap, HashSet, btree_map};
use std::error::Error;
use std::fmt::{self, Debug, Display};

use std::num::ParseIntError;
use std::ops::{AddAssign, Neg, SubAssign};
use std::str::FromStr;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

// ------------------------------------------------------------------ money --

/// An amount in cents.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Money(i64);

impl Money {
    pub const ZERO: Money = Money(0);

    pub fn cents(n: i64) -> Money {
        Money(n)
    }

    fn checked_add(self, o: Money) -> Option<Money> {
        self.0.checked_add(o.0).map(Money)
    }

    fn is_positive(self) -> bool {
        self.0 > 0
    }

    /// Interest in hundredths of a percent, rounded half to even.
    fn interest(self, basis_points: u32) -> Money {
        let raw = self.0 * i64::from(basis_points);
        let (q, r) = (raw.div_euclid(10_000), raw.rem_euclid(10_000));
        Money(q + i64::from(r > 5_000 || (r == 5_000 && q % 2 != 0)))
    }
}

impl Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0.unsigned_abs();
        let text = format!("{}.{:02}", group_digits(n / 100), n % 100);
        f.pad_integral(self.0 >= 0, "", &text)
    }
}

impl Debug for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(self, f)
    }
}

fn group_digits(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\'');
        }
        out.push(c);
    }
    out
}

impl FromStr for Money {
    type Err = BankError;

    fn from_str(s: &str) -> Result<Money, BankError> {
        let clean = s.replace('\'', "");
        let (whole, cents) = clean.split_once('.').unwrap_or((&clean, "00"));
        if cents.len() != 2 {
            return Err(BankError::Parse(format!("'{s}' needs two digits after the point")));
        }
        let negative = whole.starts_with('-');
        let whole: i64 = whole.parse()?;
        let cents: u8 = cents.parse()?;
        let total = whole.checked_abs().and_then(|w| w.checked_mul(100)).and_then(|w| w.checked_add(cents.into()));
        let total = total.ok_or(BankError::Overflow)?;
        Ok(Money(if negative { -total } else { total }))
    }
}

impl AddAssign for Money {
    fn add_assign(&mut self, o: Money) {
        self.0 += o.0;
    }
}

impl SubAssign for Money {
    fn sub_assign(&mut self, o: Money) {
        self.0 -= o.0;
    }
}

impl Neg for Money {
    type Output = Money;

    fn neg(self) -> Money {
        Money(-self.0)
    }
}

impl std::iter::Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |mut a, b| {
            a += b;
            a
        })
    }
}

impl<'a> std::iter::Sum<&'a Money> for Money {
    fn sum<I: Iterator<Item = &'a Money>>(iter: I) -> Money {
        iter.copied().sum()
    }
}

// ----------------------------------------------------------------- errors --

#[derive(Debug, Clone, PartialEq)]
pub enum BankError {
    Parse(String),
    Number(ParseIntError),
    UnknownAccount(AccountId),
    Closed(AccountId),
    Insufficient { account: AccountId, balance: Money, wanted: Money },
    NotEmpty(AccountId, Money),
    BadAmount(Money),
    Overflow,
    Corrupt { line: usize, reason: &'static str },
    Unbalanced(Money),
}

impl From<ParseIntError> for BankError {
    fn from(e: ParseIntError) -> Self {
        BankError::Number(e)
    }
}

impl Display for BankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BankError::Parse(s) => write!(f, "cannot read: {s}"),
            BankError::Number(e) => write!(f, "cannot read number: {e}"),
            BankError::UnknownAccount(a) => write!(f, "account {a} does not exist"),
            BankError::Closed(a) => write!(f, "account {a} is closed"),
            BankError::Insufficient { account, balance, wanted } => {
                write!(f, "account {account} has {balance}, not {wanted}")
            }
            BankError::NotEmpty(a, m) => write!(f, "account {a} still has {m}"),
            BankError::BadAmount(m) => write!(f, "{m} is not a valid amount"),
            BankError::Overflow => write!(f, "amount too large"),
            BankError::Corrupt { line, reason } => write!(f, "journal line {line}: {reason}"),
            BankError::Unbalanced(m) => write!(f, "books are off by {m}"),
        }
    }
}

impl Error for BankError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            BankError::Number(e) => Some(e),
            _ => None,
        }
    }
}

type Outcome<T> = Result<T, BankError>;

// --------------------------------------------------------------- accounts --

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AccountId(u32);

impl AccountId {
    fn new(n: u32) -> Option<AccountId> {
        (n > 0).then_some(AccountId(n))
    }
}

impl Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:04}", self.0)
    }
}

impl FromStr for AccountId {
    type Err = BankError;

    fn from_str(s: &str) -> Outcome<AccountId> {
        let digits = s.strip_prefix('#').ok_or_else(|| BankError::Parse(format!("account '{s}'")))?;
        AccountId::new(digits.parse()?).ok_or_else(|| BankError::Parse("account 0".to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Checking { overdraft: Money },
    Savings { basis_points: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Account {
    owner: String,
    kind: Kind,
    balance: Money,
    history: Vec<(u64, Money)>,
    open: bool,
}

impl Account {
    fn available(&self) -> Money {
        match self.kind {
            Kind::Checking { overdraft } => self.balance.checked_add(overdraft).unwrap_or(self.balance),
            Kind::Savings { .. } => self.balance,
        }
    }
}

// ---------------------------------------------------------------- journal --

#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    Open { id: AccountId, owner: String, kind: Kind },
    Deposit { to: AccountId, amount: Money },
    Withdraw { from: AccountId, amount: Money },
    Transfer { from: AccountId, to: AccountId, amount: Money, note: Option<String> },
    Interest,
    Close { id: AccountId },
}

impl Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Entry::Open { id, owner, kind } => {
                write!(f, "open {id} {} ", owner.replace(' ', "_"))?;
                match kind {
                    Kind::Checking { overdraft } => write!(f, "checking {overdraft}"),
                    Kind::Savings { basis_points } => write!(f, "savings {basis_points}"),
                }
            }
            Entry::Deposit { to, amount } => write!(f, "deposit {to} {amount}"),
            Entry::Withdraw { from, amount } => write!(f, "withdraw {from} {amount}"),
            Entry::Transfer { from, to, amount, note } => {
                write!(f, "transfer {from} {to} {amount}")?;
                note.iter().try_for_each(|n| write!(f, " {n}"))
            }
            Entry::Interest => f.write_str("interest"),
            Entry::Close { id } => write!(f, "close {id}"),
        }
    }
}

impl FromStr for Entry {
    type Err = BankError;

    fn from_str(s: &str) -> Outcome<Entry> {
        let mut words = s.splitn(5, ' ');
        let mut word = |what: &str| words.next().ok_or_else(|| BankError::Parse(format!("missing {what}")));
        let entry = match word("command")? {
            "open" => {
                let id = word("account")?.parse()?;
                let owner = word("owner")?.replace('_', " ");
                let kind = match (word("kind")?, word("terms")?) {
                    ("checking", limit) => Kind::Checking { overdraft: limit.parse()? },
                    ("savings", rate) => Kind::Savings { basis_points: rate.parse()? },
                    (other, _) => return Err(BankError::Parse(format!("account kind '{other}'"))),
                };
                Entry::Open { id, owner, kind }
            }
            "deposit" => Entry::Deposit { to: word("account")?.parse()?, amount: word("amount")?.parse()? },
            "withdraw" => Entry::Withdraw { from: word("account")?.parse()?, amount: word("amount")?.parse()? },
            "transfer" => Entry::Transfer {
                from: word("source")?.parse()?,
                to: word("target")?.parse()?,
                amount: word("amount")?.parse()?,
                note: word("note").ok().map(String::from),
            },
            "interest" => Entry::Interest,
            "close" => Entry::Close { id: word("account")?.parse()? },
            other => return Err(BankError::Parse(format!("command '{other}'"))),
        };
        Ok(entry)
    }
}

fn checksum(previous: u32, text: &str) -> u32 {
    text.bytes().fold(previous ^ 0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Receives finished journal lines.
pub trait Sink {
    fn append(&mut self, line: &str) -> std::io::Result<()>;
}

impl Sink for Vec<String> {
    fn append(&mut self, line: &str) -> std::io::Result<()> {
        self.push(line.to_string());
        Ok(())
    }
}

struct Tee<A, B>(A, B);

impl<A: Sink> Sink for Tee<A, &mut String> {
    fn append(&mut self, line: &str) -> std::io::Result<()> {
        self.0.append(line)?;
        self.1.push_str(line);
        self.1.push('\n');
        Ok(())
    }
}

// ------------------------------------------------------------------- bank --

#[derive(Debug, Clone, Default, PartialEq)]
struct Books {
    accounts: BTreeMap<AccountId, Account>,
    cash: Money,
    paid_interest: Money,
    sequence: u64,
    last_sum: u32,
}

impl Books {
    fn account(&self, id: AccountId) -> Outcome<&Account> {
        let a = self.accounts.get(&id).ok_or(BankError::UnknownAccount(id))?;
        if a.open { Ok(a) } else { Err(BankError::Closed(id)) }
    }

    /// Checks everything before anything is changed.
    fn check(&self, entry: &Entry) -> Outcome<()> {
        let amount_ok = |m: Money| if m.is_positive() { Ok(()) } else { Err(BankError::BadAmount(m)) };
        let can_pay = |id: AccountId, m: Money| {
            let a = self.account(id)?;
            if a.available() < m {
                return Err(BankError::Insufficient { account: id, balance: a.balance, wanted: m });
            }
            Ok(())
        };
        match entry {
            Entry::Open { id, .. } if self.accounts.contains_key(id) => {
                Err(BankError::Parse(format!("account {id} exists")))
            }
            Entry::Open { .. } | Entry::Interest => Ok(()),
            Entry::Deposit { to, amount } => {
                amount_ok(*amount)?;
                self.account(*to)?.balance.checked_add(*amount).ok_or(BankError::Overflow).map(drop)
            }
            Entry::Withdraw { from, amount } => {
                amount_ok(*amount)?;
                can_pay(*from, *amount)
            }
            Entry::Transfer { from, to, amount, .. } => {
                amount_ok(*amount)?;
                self.account(*to)?;
                can_pay(*from, *amount)
            }
            Entry::Close { id } => match self.account(*id)?.balance {
                Money(0) => Ok(()),
                rest => Err(BankError::NotEmpty(*id, rest)),
            },
        }
    }

    fn book(&mut self, id: AccountId, amount: Money) {
        let n = self.sequence;
        if let Some(a) = self.accounts.get_mut(&id) {
            a.balance += amount;
            a.history.push((n, amount));
        }
    }

    fn apply(&mut self, entry: &Entry) {
        self.sequence += 1;
        match entry {
            Entry::Open { id, owner, kind } => {
                let account = Account {
                    owner: owner.clone(),
                    kind: kind.clone(),
                    balance: Money::ZERO,
                    history: Vec::new(),
                    open: true,
                };
                self.accounts.insert(*id, account);
            }
            Entry::Deposit { to, amount } => {
                self.cash += *amount;
                self.book(*to, *amount);
            }
            Entry::Withdraw { from, amount } => {
                self.cash -= *amount;
                self.book(*from, -*amount);
            }
            Entry::Transfer { from, to, amount, .. } => {
                self.book(*from, -*amount);
                self.book(*to, *amount);
            }
            Entry::Interest => {
                let due: Vec<(AccountId, Money)> = self
                    .accounts
                    .iter()
                    .filter_map(|(id, a)| match a.kind {
                        Kind::Savings { basis_points } if a.open => Some((*id, a.balance.interest(basis_points))),
                        _ => None,
                    })
                    .filter(|(_, m)| m.is_positive())
                    .collect();
                for (id, m) in due {
                    self.paid_interest += m;
                    self.book(id, m);
                }
            }
            Entry::Close { id } => {
                if let btree_map::Entry::Occupied(mut slot) = self.accounts.entry(*id) {
                    slot.get_mut().open = false;
                }
            }
        }
    }

    /// Everything that customers own came in as cash or interest.
    fn audit(&self) -> Outcome<()> {
        let owned: Money = self.accounts.values().map(|a| a.balance).sum();
        let mut expected = self.cash;
        expected += self.paid_interest;
        expected -= owned;
        if expected == Money::ZERO { Ok(()) } else { Err(BankError::Unbalanced(expected)) }
    }
}

pub struct Bank<S: Sink> {
    books: Books,
    journal: S,
}

impl<S: Sink> Bank<S> {
    pub fn new(journal: S) -> Self {
        Bank { books: Books::default(), journal }
    }

    fn execute(&mut self, entry: Entry) -> Result<u64, Box<dyn Error>> {
        self.books.check(&entry)?;
        let body = format!("{} {entry}", self.books.sequence + 1);
        let sum = checksum(self.books.last_sum, &body);
        self.journal.append(&format!("{sum:08x} {body}"))?;
        self.books.last_sum = sum;
        self.books.apply(&entry);
        Ok(self.books.sequence)
    }

    fn statement(&self, id: AccountId) -> Outcome<String> {
        let a = self.books.accounts.get(&id).ok_or(BankError::UnknownAccount(id))?;
        let mut out = format!("{id} {} ({})\n", a.owner, if a.open { "open" } else { "closed" });
        let mut running = Money::ZERO;
        for (n, amount) in &a.history {
            running += *amount;
            out += &format!("  {n:>3} {:>+12} {running:>12}\n", amount);
        }
        Ok(out)
    }
}

/// Reads a journal again. A damaged last line is what a crash leaves behind and is dropped;
/// damage anywhere else is an error.
fn recover(text: &str) -> Outcome<(Books, Option<usize>)> {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let mut books = Books::default();
    for (i, line) in lines.iter().enumerate() {
        let corrupt = |reason| BankError::Corrupt { line: i + 1, reason };
        let parsed = (|| {
            let (sum, body) = line.split_once(' ').ok_or(corrupt("no checksum"))?;
            let sum = u32::from_str_radix(sum, 16).map_err(|_| corrupt("bad checksum"))?;
            if checksum(books.last_sum, body) != sum {
                return Err(corrupt("checksum differs"));
            }
            let (n, entry) = body.split_once(' ').ok_or(corrupt("no sequence number"))?;
            if n.parse() != Ok(books.sequence + 1) {
                return Err(corrupt("wrong sequence number"));
            }
            Ok((sum, entry.parse::<Entry>()?))
        })();
        match parsed {
            Ok((sum, entry)) => {
                books.check(&entry)?;
                books.apply(&entry);
                books.last_sum = sum;
            }
            Err(_) if i + 1 == lines.len() => return Ok((books, Some(i + 1))),
            Err(e) => return Err(e),
        }
    }
    books.audit()?;
    Ok((books, None))
}

// ------------------------------------------------------------- concurrent --



/// Several tellers send requests to one shared bank.
fn tellers(threads: u32, requests: u32) -> Result<(Money, u64, usize), Box<dyn Error>> {
    let bank = Rc::new(RefCell::new(Bank::new(Vec::new())));
    let processed = Cell::new(0u64);
    let id = |n: u32| AccountId::new(n).expect("not zero");
    {
        let mut b = bank.borrow_mut();
        for n in 1..=threads {
            let kind = Kind::Checking { overdraft: Money::ZERO };
            b.execute(Entry::Open { id: id(n), owner: format!("owner {n}"), kind }).map_err(|e| e.to_string())?;
            b.execute(Entry::Deposit { to: id(n), amount: Money::cents(100_000) }).map_err(|e| e.to_string())?;
        }
    }
    let refused: usize = (1..=threads)
        .map(|n| {
            let bank = Rc::clone(&bank);
                let mut refused = 0;
                for i in 0..requests {
                    let to = id((n + i) % threads + 1);
                    let entry = Entry::Transfer { from: id(n), to, amount: Money::cents(i64::from(i % 50) + 1), note: None };
                    if bank.borrow_mut().execute(entry).is_err() {
                        refused += 1;
                    }
                    processed.set(processed.get() + 1);
                }
                refused
        })
        .sum();
    let bank = bank.borrow_mut();
    bank.books.audit()?;
    let text = bank.journal.join("\n");
    let (again, torn) = recover(&text)?;
    if again != bank.books || torn.is_some() {
        return Err("recovery gives other books".into());
    }
    Ok((bank.books.accounts.values().map(|a| a.balance).sum(), processed.get(), refused))
}

const SCRIPT: &str = "\
open #0001 Ada_Lovelace checking 500.00
open #0002 Bo savings 125
open #0001 Again checking 0.00
deposit #0001 1'250.75
deposit #0002 10'000.00
transfer #0001 #0002 1500.00 rent for May
transfer #0001 #0002 251.00
withdraw #0002 0.50
interest
deposit #0003 1.00
deposit #0002 -5.00
withdraw #0002 ten
transfer #0001 #0002 1.5
open #0005 Eve gold 7
borrow #0001 5.00
close #0002
open #0004 Cy savings 0
close #0004
deposit #0004 1.00
withdraw #0002
interest";

fn once() -> Result<(), Box<dyn Error>> {
    let scale: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(100);
    let mut echo = String::new();
    let mut bank = Bank::new(Tee(Vec::<String>::new(), &mut echo));
    let mut problems: HashMap<String, usize> = HashMap::new();
    for line in SCRIPT.lines() {
        let result = line.parse::<Entry>().map_err(Into::into).and_then(|e| bank.execute(e));
        match result {
            Ok(n) => println!("{n:>3} {line}"),
            Err(e) => {
                let kind = if e.to_string().starts_with("cannot read") { "input" } else { "refused" };
                *problems.entry(kind.to_string()).or_default() += 1;
                println!("  ! {line}: {e}");
            }
        }
    }
    let mut problems: Vec<_> = problems.into_iter().collect();
    problems.sort_by_key(|(k, n)| (std::cmp::Reverse(*n), k.clone()));
    println!("{problems:?}");
    for id in ["#0001", "#0002", "#0004", "#0009"] {
        match bank.statement(id.parse()?) {
            Ok(s) => print!("{s}"),
            Err(e) => println!("{e}"),
        }
    }
    bank.books.audit()?;
    let Bank { books, journal: Tee(lines, _) } = bank;
    let text = lines.join("\n");
    println!("{text}");
    println!("echo is {}", if echo.trim_end() == text { "the same" } else { "different" });

    let (again, torn) = recover(&text)?;
    println!("recovered {} entries, equal {}, torn {torn:?}", again.sequence, again == books);
    let torn_text = &text[..text.len() - 5];
    let (partial, torn) = recover(torn_text)?;
    println!("after a crash: {} entries, dropped line {}", partial.sequence, torn.unwrap_or(0));
    for (from, to) in [("1'250.75", "9'250.75"), (" interest", " Interest"), ("deposit", "withdraw")] {
        match recover(&text.replacen(from, to, 1)) {
            Ok((b, _)) => println!("{from} -> {to}: accepted, {} entries", b.sequence),
            Err(e) => println!("{from} -> {to}: {e}"),
        }
    }
    let unique: HashSet<&str> = lines.iter().filter_map(|l| l.split(' ').nth(2)).collect();
    println!("{} kinds of entries", unique.len());

    match tellers(4, scale) {
        Ok((total, n, _)) => println!("tellers: total {total}, {n} requests"),
        Err(e) => println!("tellers: {e}"),
    }
    Ok(())
}

fn id(n: u32) -> AccountId {
    AccountId::new(n).unwrap()
}

fn sample() -> Bank<Vec<String>> {
    let mut b = Bank::new(vec![]);
    for line in ["open #1 A checking 10.00", "open #2 B savings 250", "deposit #1 100.00", "transfer #1 #2 60.00 x y"] {
        b.execute(line.parse().unwrap()).unwrap();
    }
    b
}

#[test]
fn money_text() {
    for s in ["0.00", "-12.34", "1'000.05", "1'234'567.89"] {
        assert_eq!(s.parse::<Money>().unwrap().to_string(), s);
    }
    assert_eq!("-0.50".parse(), Ok(Money(-50)));
    assert!("1.234".parse::<Money>().is_err());
    assert_eq!(format!("[{:>8}] [{:<+8}]", Money(-150), Money(150)), "[   -1.50] [+1.50   ]");
}

#[test]
fn interest_rounds_to_even() {
    assert_eq!(Money(100).interest(50), Money(0));
    assert_eq!(Money(300).interest(50), Money(2));
    assert_eq!(Money(10_000).interest(125), Money(125));
}

#[test]
fn overdraft_limit() {
    let mut b = sample();
    assert!(b.execute(Entry::Withdraw { from: id(1), amount: Money(5_000) }).is_ok());
    let e = b.execute(Entry::Withdraw { from: id(1), amount: Money(1) }).unwrap_err();
    assert_eq!(
        e.to_string(),
        BankError::Insufficient { account: id(1), balance: Money(-1000), wanted: Money(1) }.to_string()
    );
    assert_eq!(b.books.audit(), Ok(()));
}

#[test]
fn entries_round_trip() {
    let b = sample();
    for line in &b.journal {
        let body = line.splitn(3, ' ').nth(2).unwrap();
        assert_eq!(body.parse::<Entry>().unwrap().to_string(), body);
    }
}

#[test]
fn recovery() {
    let b = sample();
    let text = b.journal.join("\n");
    assert_eq!(recover(&text), Ok((b.books.clone(), None)));
    let damaged = text.replace("deposit", "Deposit");
    assert_eq!(recover(&damaged).unwrap_err(), BankError::Corrupt { line: 3, reason: "checksum differs" });
}

#[test]
fn threads_keep_the_total() {
    let (total, _, refused) = tellers(3, 200).unwrap();
    assert_eq!(total, Money(300_000));
    assert_eq!(refused, 0);
}
fn main() { for _ in 0..300 { let _ = once(); } }
