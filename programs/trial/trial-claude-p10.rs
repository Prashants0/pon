//! A small bank with transfers, typed errors and a history.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct AccountId(u32);

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Formats cents as a decimal amount.
fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

#[derive(Debug, PartialEq, Eq)]
enum BankError {
    UnknownAccount(AccountId),
    InsufficientFunds { account: AccountId, missing: i64 },
    InvalidAmount(i64),
    SameAccount(AccountId),
    Frozen(AccountId),
}

impl fmt::Display for BankError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAccount(id) => write!(f, "account {id} does not exist"),
            Self::InsufficientFunds { account, missing } => {
                write!(f, "account {account} is short of {}", money(*missing))
            }
            Self::InvalidAmount(amount) => write!(f, "{} is not a valid amount", money(*amount)),
            Self::SameAccount(id) => write!(f, "cannot transfer from {id} to itself"),
            Self::Frozen(id) => write!(f, "account {id} is frozen"),
        }
    }
}

impl Error for BankError {}

#[derive(Debug, Clone, Copy)]
enum Transaction {
    Deposit { to: AccountId, amount: i64 },
    Withdrawal { from: AccountId, amount: i64 },
    Transfer { from: AccountId, to: AccountId, amount: i64 },
}

impl Transaction {
    /// How much the transaction changed one account, if it was involved.
    fn effect_on(&self, id: AccountId) -> Option<(i64, String)> {
        match *self {
            Self::Deposit { to, amount } if to == id => Some((amount, "deposit".into())),
            Self::Withdrawal { from, amount } if from == id => Some((-amount, "withdrawal".into())),
            Self::Transfer { from, to, amount } if from == id => Some((-amount, format!("to {to}"))),
            Self::Transfer { from, to, amount } if to == id => Some((amount, format!("from {from}"))),
            _ => None,
        }
    }
}

struct Account {
    owner: String,
    balance: i64,
    frozen: bool,
}

#[derive(Default)]
struct Bank {
    accounts: BTreeMap<AccountId, Account>,
    history: Vec<Transaction>,
}

impl Bank {
    fn open(&mut self, owner: &str) -> AccountId {
        let id = AccountId(100 + self.accounts.len() as u32);
        self.accounts.insert(id, Account { owner: owner.to_string(), balance: 0, frozen: false });
        id
    }

    /// Finds an account that may be used.
    fn active(&mut self, id: AccountId) -> Result<&mut Account, BankError> {
        match self.accounts.get_mut(&id) {
            None => Err(BankError::UnknownAccount(id)),
            Some(account) if account.frozen => Err(BankError::Frozen(id)),
            Some(account) => Ok(account),
        }
    }

    fn deposit(&mut self, to: AccountId, amount: i64) -> Result<(), BankError> {
        check_amount(amount)?;
        self.active(to)?.balance += amount;
        self.history.push(Transaction::Deposit { to, amount });
        Ok(())
    }

    fn withdraw(&mut self, from: AccountId, amount: i64) -> Result<(), BankError> {
        self.take(from, amount)?;
        self.history.push(Transaction::Withdrawal { from, amount });
        Ok(())
    }

    fn transfer(&mut self, from: AccountId, to: AccountId, amount: i64) -> Result<(), BankError> {
        if from == to {
            return Err(BankError::SameAccount(from));
        }
        self.active(to)?; // check the target before any money moves
        self.take(from, amount)?;
        self.active(to)?.balance += amount;
        self.history.push(Transaction::Transfer { from, to, amount });
        Ok(())
    }

    fn take(&mut self, from: AccountId, amount: i64) -> Result<(), BankError> {
        check_amount(amount)?;
        let account = self.active(from)?;
        if account.balance < amount {
            let missing = amount - account.balance;
            return Err(BankError::InsufficientFunds { account: from, missing });
        }
        account.balance -= amount;
        Ok(())
    }

    fn print_statement(&self) {
        for (&id, account) in &self.accounts {
            let note = if account.frozen { " (frozen)" } else { "" };
            println!("{id} {}{note}", account.owner);
            for (change, text) in self.history.iter().filter_map(|t| t.effect_on(id)) {
                println!("    {text:<12} {:>10}", money(change));
            }
            println!("    {:<12} {:>10}", "balance", money(account.balance));
        }
    }
}

fn check_amount(amount: i64) -> Result<(), BankError> {
    if amount > 0 { Ok(()) } else { Err(BankError::InvalidAmount(amount)) }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut bank = Bank::default();
    let [ada, ben, cleo] = ["Ada", "Ben", "Cleo"].map(|name| bank.open(name));
    bank.deposit(ada, 125_000)?;
    bank.deposit(ben, 40_050)?;
    bank.transfer(ada, ben, 30_025)?;
    bank.transfer(ben, cleo, 65_000)?;
    bank.withdraw(cleo, 9_999)?;
    bank.active(cleo)?.frozen = true;

    println!("Refused:");
    let attempts = [
        bank.transfer(ben, ada, 10_000),
        bank.transfer(ada, cleo, 500),
        bank.transfer(ada, AccountId(999), 500),
        bank.transfer(ada, ada, 500),
        bank.deposit(ben, -200),
    ];
    for error in attempts.into_iter().filter_map(Result::err) {
        println!("  {error}");
    }

    println!("\nStatement:");
    bank.print_statement();
    let total: i64 = bank.accounts.values().map(|a| a.balance).sum();
    println!("Total held: {}", money(total));
    Ok(())
}
