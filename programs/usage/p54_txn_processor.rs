use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug)]
enum ParseAmtErr {
    Negative(i64),
    BadFormat(String),
}

#[derive(Debug)]
enum TxnError {
    Amount(ParseAmtErr),
    UnknownOp(String),
    BadArity(&'static str),
    Insufficient { acct: String, need: i64, have: i64 },
}

impl From<ParseAmtErr> for TxnError {
    fn from(e: ParseAmtErr) -> Self {
        TxnError::Amount(e)
    }
}

impl fmt::Display for TxnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Amount(ParseAmtErr::Negative(v)) => write!(f, "negative amount {v}"),
            Self::Amount(ParseAmtErr::BadFormat(s)) => write!(f, "bad amount '{s}'"),
            Self::UnknownOp(op) => write!(f, "unknown op '{op}'"),
            Self::BadArity(op) => write!(f, "wrong argument count for {op}"),
            Self::Insufficient { acct, need, have } => {
                write!(f, "account {acct} needs {need} but has {have}")
            }
        }
    }
}

fn parse_cents(s: &str) -> Result<i64, ParseAmtErr> {
    let val: i64 = s.parse().map_err(|_| ParseAmtErr::BadFormat(s.to_string()))?;
    if val <= 0 {
        return Err(ParseAmtErr::Negative(val));
    }
    Ok(val)
}

fn execute_line(balances: &mut BTreeMap<String, i64>, line: &str) -> Result<(), TxnError> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let Some(&op) = toks.first() else {
        return Ok(());
    };
    match op {
        "DEPOSIT" => {
            if toks.len() != 3 {
                return Err(TxnError::BadArity("DEPOSIT"));
            }
            let amt = parse_cents(toks[2])?;
            *balances.entry(toks[1].to_string()).or_insert(0) += amt;
        }
        "WITHDRAW" => {
            if toks.len() != 3 {
                return Err(TxnError::BadArity("WITHDRAW"));
            }
            let amt = parse_cents(toks[2])?;
            let bal = balances.entry(toks[1].to_string()).or_insert(0);
            if *bal < amt {
                return Err(TxnError::Insufficient {
                    acct: toks[1].to_string(),
                    need: amt,
                    have: *bal,
                });
            }
            *bal -= amt;
        }
        "XFER" => {
            if toks.len() != 4 {
                return Err(TxnError::BadArity("XFER"));
            }
            let amt = parse_cents(toks[3])?;
            let have = *balances.get(toks[1]).unwrap_or(&0);
            if have < amt {
                return Err(TxnError::Insufficient {
                    acct: toks[1].to_string(),
                    need: amt,
                    have,
                });
            }
            *balances.entry(toks[1].to_string()).or_insert(0) -= amt;
            *balances.entry(toks[2].to_string()).or_insert(0) += amt;
        }
        other => return Err(TxnError::UnknownOp(other.to_string())),
    }
    Ok(())
}

fn main() {
    let script = [
        "DEPOSIT alice 5000",
        "DEPOSIT bob 1500",
        "XFER alice bob 1200",
        "WITHDRAW bob 3000",
        "DEPOSIT carol -50",
        "XFER alice carol 800",
        "FREEZE alice",
        "WITHDRAW alice 500",
    ];
    let mut balances = BTreeMap::new();
    for (idx, line) in script.iter().enumerate() {
        match execute_line(&mut balances, line) {
            Ok(()) => println!("#{}: OK ({line})", idx + 1),
            Err(e) => println!("#{}: ERR {e}", idx + 1),
        }
    }
    for (k, v) in &balances {
        println!("BAL {k} = {v}");
    }
}
