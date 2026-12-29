use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug)]
struct Transfer {
    from: &'static str,
    to: &'static str,
    cents: u64,
}

#[derive(Debug)]
enum Error {
    SameAccount,
    ZeroAmount,
    Unknown(&'static str),
    InsufficientFunds,
    BalanceOverflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SameAccount => write!(f, "same account"),
            Self::ZeroAmount => write!(f, "amount must be positive"),
            Self::Unknown(name) => write!(f, "unknown account {name}"),
            Self::InsufficientFunds => write!(f, "insufficient funds"),
            Self::BalanceOverflow => write!(f, "balance limit exceeded"),
        }
    }
}

struct Bank {
    balances: BTreeMap<&'static str, u64>,
    history: Vec<Transfer>,
}

impl Bank {
    fn balance(&self, name: &'static str) -> Result<u64, Error> {
        self.balances.get(name).copied().ok_or(Error::Unknown(name))
    }

    fn transfer(&mut self, request: Transfer) -> Result<(), Error> {
        let Transfer { from, to, cents } = request;
        if from == to {
            return Err(Error::SameAccount);
        }
        if cents == 0 {
            return Err(Error::ZeroAmount);
        }
        let debit = self
            .balance(from)?
            .checked_sub(cents)
            .ok_or(Error::InsufficientFunds)?;
        let credit = self
            .balance(to)?
            .checked_add(cents)
            .ok_or(Error::BalanceOverflow)?;

        self.balances.insert(from, debit);
        self.balances.insert(to, credit);
        self.history.push(request);
        Ok(())
    }
}

fn money(cents: u64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn main() {
    let mut bank = Bank {
        balances: BTreeMap::from([("Ada", 5000), ("Bea", 800), ("Cam", 350)]),
        history: Vec::new(),
    };
    let opening: u64 = bank.balances.values().sum();
    for (from, to, cents) in [
        ("Ada", "Cam", 1250),
        ("Cam", "Bea", 400),
        ("Bea", "Ada", 1900),
        ("Ada", "Ada", 50),
        ("Cam", "Dan", 100),
        ("Ada", "Bea", 0),
        ("Bea", "Ada", 135),
    ] {
        if let Err(error) = bank.transfer(Transfer { from, to, cents }) {
            println!("Declined {from} → {to} {}: {error}", money(cents));
        }
    }

    println!("Posted transfers");
    for t in bank.history {
        println!("{} → {}  {}", t.from, t.to, money(t.cents));
    }
    println!("Closing balances");
    for (name, &amount) in &bank.balances {
        println!("{name}  {:>8}", money(amount));
    }
    let closing: u64 = bank.balances.values().sum();
    assert_eq!(opening, closing);
    println!("Total {}", money(closing));
}
