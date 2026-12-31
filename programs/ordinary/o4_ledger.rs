// A bank ledger: transfers between accounts with error enums, `From` conversions and `?`.
use std::collections::BTreeMap;
use std::fmt;
use std::num::ParseIntError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Cents(i64);

impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let text = format!("{sign}{}.{:02}", self.0.abs() / 100, self.0.abs() % 100);
        f.pad(&text)
    }
}

#[derive(Debug, PartialEq)]
enum AmountError {
    Empty,
    Number(ParseIntError),
    TooManyDecimals(usize),
    Negative,
}

impl From<ParseIntError> for AmountError {
    fn from(e: ParseIntError) -> Self {
        AmountError::Number(e)
    }
}

impl fmt::Display for AmountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AmountError::Empty => f.write_str("no amount"),
            AmountError::Number(e) => write!(f, "bad number ({e})"),
            AmountError::TooManyDecimals(n) => write!(f, "{n} decimals, at most 2"),
            AmountError::Negative => f.write_str("the amount is negative"),
        }
    }
}

impl std::str::FromStr for Cents {
    type Err = AmountError;
    fn from_str(s: &str) -> Result<Self, AmountError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(AmountError::Empty);
        }
        if s.starts_with('-') {
            return Err(AmountError::Negative);
        }
        let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
        if frac.len() > 2 {
            return Err(AmountError::TooManyDecimals(frac.len()));
        }
        let whole: i64 = whole.parse()?;
        let frac: i64 = if frac.is_empty() { 0 } else { format!("{frac:0<2}").parse()? };
        Ok(Cents(whole * 100 + frac))
    }
}

#[derive(Debug, PartialEq)]
enum LedgerError {
    UnknownAccount(String),
    Insufficient { account: String, balance: Cents, needed: Cents },
    Frozen(String),
    SameAccount,
    Amount(AmountError),
    Syntax { line: usize, reason: &'static str },
}

impl From<AmountError> for LedgerError {
    fn from(e: AmountError) -> Self {
        LedgerError::Amount(e)
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::UnknownAccount(name) => write!(f, "no account `{name}`"),
            LedgerError::Insufficient { account, balance, needed } => write!(f, "`{account}` has {balance}, needs {needed}"),
            LedgerError::Frozen(name) => write!(f, "`{name}` is frozen"),
            LedgerError::SameAccount => f.write_str("both accounts are the same"),
            LedgerError::Amount(e) => write!(f, "amount: {e}"),
            LedgerError::Syntax { line, reason } => write!(f, "line {line}: {reason}"),
        }
    }
}

impl std::error::Error for LedgerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        None
    }
}

#[derive(Debug, Default)]
struct Account {
    balance: Cents,
    overdraft: Cents,
    frozen: bool,
    history: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Deposit(Cents),
    Withdrawal(Cents),
    In { from: String, amount: Cents },
    Out { to: String, amount: Cents },
}

#[derive(Default)]
struct Ledger {
    accounts: BTreeMap<String, Account>,
    applied: usize,
}

impl Ledger {
    fn account(&mut self, name: &str) -> Result<&mut Account, LedgerError> {
        let account = self.accounts.get_mut(name).ok_or_else(|| LedgerError::UnknownAccount(name.to_string()))?;
        if account.frozen {
            return Err(LedgerError::Frozen(name.to_string()));
        }
        Ok(account)
    }

    fn open(&mut self, name: &str, overdraft: Cents) {
        self.accounts.entry(name.to_string()).or_default().overdraft = overdraft;
    }

    fn deposit(&mut self, name: &str, amount: Cents) -> Result<Cents, LedgerError> {
        let account = self.account(name)?;
        account.balance.0 += amount.0;
        account.history.push(Entry::Deposit(amount));
        Ok(account.balance)
    }

    fn withdraw(&mut self, name: &str, amount: Cents) -> Result<Cents, LedgerError> {
        let account = self.account(name)?;
        if account.balance.0 + account.overdraft.0 < amount.0 {
            return Err(LedgerError::Insufficient { account: name.to_string(), balance: account.balance, needed: amount });
        }
        account.balance.0 -= amount.0;
        account.history.push(Entry::Withdrawal(amount));
        Ok(account.balance)
    }

    fn transfer(&mut self, from: &str, to: &str, amount: Cents) -> Result<(), LedgerError> {
        if from == to {
            return Err(LedgerError::SameAccount);
        }
        // The receiver is looked at first, so nothing is taken if it cannot get it.
        self.account(to)?;
        self.withdraw(from, amount)?;
        let source = self.account(from)?;
        source.history.pop();
        source.history.push(Entry::Out { to: to.to_string(), amount });
        let target = self.account(to)?;
        target.balance.0 += amount.0;
        target.history.push(Entry::In { from: from.to_string(), amount });
        Ok(())
    }

    fn apply(&mut self, line_no: usize, line: &str) -> Result<(), LedgerError> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let syntax = |reason| LedgerError::Syntax { line: line_no, reason };
        match words.as_slice() {
            ["open", name] => self.open(name, Cents(0)),
            ["open", name, "overdraft", limit] => self.open(name, limit.parse()?),
            ["deposit", name, amount] => {
                self.deposit(name, amount.parse()?)?;
            }
            ["withdraw", name, amount] => {
                self.withdraw(name, amount.parse()?)?;
            }
            ["transfer", amount, "from", from, "to", to] => self.transfer(from, to, amount.parse()?)?,
            ["freeze", name] => self.account(name)?.frozen = true,
            ["transfer", ..] => return Err(syntax("write `transfer AMOUNT from A to B`")),
            [] => return Ok(()),
            _ => return Err(syntax("unknown command")),
        }
        self.applied += 1;
        Ok(())
    }
}

const SCRIPT: &str = "
open alice
open bob overdraft 50.00
open carol
deposit alice 120.50
deposit bob 10
transfer 70.25 from alice to bob
transfer 100 from alice to carol
withdraw bob 125.2
withdraw bob 5.055
transfer 5 from bob to bob
deposit dave 1
deposit carol -3
deposit carol 12.x
freeze carol
transfer 1 from alice to carol
transfer 1 alice carol
withdraw bob 5.05
close bob
deposit alice 0.5
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut ledger = Ledger::default();
    for (i, line) in SCRIPT.lines().enumerate() {
        if let Err(e) = ledger.apply(i + 1, line) {
            println!("{:>2}: {line:<34} -> {e}", i + 1);
        }
    }
    println!("{} commands applied", ledger.applied);
    let total: i64 = ledger.accounts.values().map(|a| a.balance.0).sum();
    for (name, account) in &ledger.accounts {
        println!("{name:<6}{:>10}{}", account.balance, if account.frozen { "  (frozen)" } else { "" });
        for entry in &account.history {
            let text = match entry {
                Entry::Deposit(a) => format!("deposit {a}"),
                Entry::Withdrawal(a) => format!("withdrawal {a}"),
                Entry::In { from, amount } => format!("{amount} from {from}"),
                Entry::Out { to, amount } => format!("{amount} to {to}"),
            };
            println!("        {text}");
        }
    }
    println!("total {}", Cents(total));
    let amount: Cents = "19.9".parse().map_err(LedgerError::from)?;
    println!("parsed {amount:>8}|{:<8}|{:^9}|", Cents(-5), Cents(123456));
    ledger.withdraw("alice", "1000".parse().map_err(LedgerError::from)?)?;
    println!("not reached");
    Ok(())
}
