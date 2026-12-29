use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug)]
enum BankError {
    AccountNotFound(String),
    InsufficientFunds { id: String, available: i64, requested: i64 },
    InvalidAmount(i64),
    SameAccount(String),
    AccountFrozen(String),
}

impl fmt::Display for BankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccountNotFound(id) => write!(f, "account '{id}' not found"),
            Self::InsufficientFunds { id, available, requested } => write!(
                f, "insufficient funds in '{id}' (have {}, need {})",
                fmt_cents(*available), fmt_cents(*requested),
            ),
            Self::InvalidAmount(amt) => write!(f, "amount must be positive (got {})", fmt_cents(*amt)),
            Self::SameAccount(id) => write!(f, "cannot transfer from '{id}' to itself"),
            Self::AccountFrozen(id) => write!(f, "account '{id}' is frozen"),
        }
    }
}

impl std::error::Error for BankError {}

fn fmt_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}${}.{:02}", abs / 100, abs % 100)
}

struct Account {
    owner: String,
    balance: i64,
    frozen: bool,
}

struct Bank {
    accounts: BTreeMap<String, Account>,
    history: Vec<String>,
}

impl Bank {
    fn new() -> Self {
        Self { accounts: BTreeMap::new(), history: Vec::new() }
    }

    fn open(&mut self, id: &str, owner: &str, opening_cents: i64) {
        self.accounts.insert(id.into(), Account { owner: owner.into(), balance: opening_cents, frozen: false });
        self.history.push(format!("OPEN     {id} ({owner}) {}", fmt_cents(opening_cents)));
    }

    fn set_frozen(&mut self, id: &str, frozen: bool) -> Result<(), BankError> {
        let acct = self.accounts.get_mut(id).ok_or_else(|| BankError::AccountNotFound(id.into()))?;
        acct.frozen = frozen;
        self.history.push(format!("STATUS   {id} frozen={frozen}"));
        Ok(())
    }

    fn deposit(&mut self, id: &str, cents: i64) -> Result<(), BankError> {
        if cents <= 0 { return Err(BankError::InvalidAmount(cents)); }
        let acct = self.accounts.get_mut(id).ok_or_else(|| BankError::AccountNotFound(id.into()))?;
        if acct.frozen { return Err(BankError::AccountFrozen(id.into())); }
        acct.balance += cents;
        self.history.push(format!("DEPOSIT  {id} +{}", fmt_cents(cents)));
        Ok(())
    }

    fn transfer(&mut self, from: &str, to: &str, cents: i64) -> Result<(), BankError> {
        if cents <= 0 { return Err(BankError::InvalidAmount(cents)); }
        if from == to { return Err(BankError::SameAccount(from.into())); }
        let src = self.accounts.get(from).ok_or_else(|| BankError::AccountNotFound(from.into()))?;
        if src.frozen { return Err(BankError::AccountFrozen(from.into())); }
        if src.balance < cents {
            return Err(BankError::InsufficientFunds { id: from.into(), available: src.balance, requested: cents });
        }
        let dst = self.accounts.get(to).ok_or_else(|| BankError::AccountNotFound(to.into()))?;
        if dst.frozen { return Err(BankError::AccountFrozen(to.into())); }

        self.accounts.get_mut(from).unwrap().balance -= cents;
        self.accounts.get_mut(to).unwrap().balance += cents;
        self.history.push(format!("TRANSFER {from} -> {to} {}", fmt_cents(cents)));
        Ok(())
    }

    fn record(&mut self, label: &str, res: Result<(), BankError>) {
        if let Err(err) = res {
            self.history.push(format!("REJECTED {label}: {err}"));
        }
    }
}

fn main() {
    let mut bank = Bank::new();
    bank.open("CHK-01", "Alice Park", 150_000);
    bank.open("SAV-02", "Bob Rivera", 80_000);
    bank.open("BUS-03", "Cedar Studio", 45_000);

    let r = bank.deposit("CHK-01", 25_000); bank.record("deposit CHK-01", r);
    let r = bank.transfer("CHK-01", "SAV-02", 40_000); bank.record("transfer CHK-01->SAV-02", r);
    let r = bank.transfer("BUS-03", "CHK-01", 90_000); bank.record("transfer BUS-03->CHK-01", r);
    let r = bank.transfer("SAV-02", "SAV-02", 5_000); bank.record("transfer SAV-02->SAV-02", r);
    let r = bank.deposit("BUS-03", -500); bank.record("deposit BUS-03", r);
    let r = bank.transfer("CHK-01", "UNKNOWN", 1_000); bank.record("transfer CHK-01->UNKNOWN", r);
    let r = bank.set_frozen("BUS-03", true); bank.record("freeze BUS-03", r);
    let r = bank.transfer("BUS-03", "SAV-02", 10_000); bank.record("transfer BUS-03->SAV-02", r);

    println!("Transaction History:");
    for (i, entry) in bank.history.iter().enumerate() {
        println!("  {:>2}. {entry}", i + 1);
    }

    println!("\nFinal Account Statement:");
    println!("{:<8} {:<16} {:<8} {:>12}", "ID", "Owner", "State", "Balance");
    println!("{}", "-".repeat(48));
    let mut total = 0;
    for (id, acct) in &bank.accounts {
        total += acct.balance;
        let state = if acct.frozen { "FROZEN" } else { "ACTIVE" };
        println!("{:<8} {:<16} {:<8} {:>12}", id, acct.owner, state, fmt_cents(acct.balance));
    }
    println!("{}\n{:<34} {:>12}", "-".repeat(48), "TOTAL DEPOSITS", fmt_cents(total));
}
