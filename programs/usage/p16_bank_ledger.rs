use std::collections::BTreeMap;

#[derive(Debug, Clone)]
struct Account {
    balance: i64,
    overdraft_limit: i64,
    tx_count: usize,
}

#[derive(Debug, Clone)]
struct Entry {
    tx_id: u64,
    from: String,
    to: String,
    amount: i64,
    memo: String,
}

struct Ledger {
    accounts: BTreeMap<String, Account>,
    journal: Vec<Entry>,
    next_tx: u64,
}

impl Ledger {
    fn new() -> Self {
        Self {
            accounts: BTreeMap::new(),
            journal: Vec::new(),
            next_tx: 1,
        }
    }

    fn open(&mut self, id: &str, opening: i64, overdraft_limit: i64) {
        self.accounts.insert(
            id.to_string(),
            Account {
                balance: opening,
                overdraft_limit,
                tx_count: 0,
            },
        );
    }

    fn transfer(&mut self, from: &str, to: &str, amount: i64, memo: &str) -> Result<u64, String> {
        if amount <= 0 {
            return Err("amount must be positive".to_string());
        }
        if from == to {
            return Err("self-transfer forbidden".to_string());
        }
        let src = self
            .accounts
            .get(from)
            .ok_or_else(|| format!("unknown account {from}"))?;
        if !self.accounts.contains_key(to) {
            return Err(format!("unknown account {to}"));
        }
        if src.balance - amount < -src.overdraft_limit {
            return Err(format!("insufficient funds in {from}"));
        }

        let src_mut = self.accounts.get_mut(from).unwrap();
        src_mut.balance -= amount;
        src_mut.tx_count += 1;

        let dst_mut = self.accounts.get_mut(to).unwrap();
        dst_mut.balance += amount;
        dst_mut.tx_count += 1;

        let tx_id = self.next_tx;
        self.next_tx += 1;
        self.journal.push(Entry {
            tx_id,
            from: from.to_string(),
            to: to.to_string(),
            amount,
            memo: memo.to_string(),
        });
        Ok(tx_id)
    }

    fn batch(&mut self, ops: &[(&str, &str, i64, &str)]) -> Result<Vec<u64>, String> {
        let snapshot_accts = self.accounts.clone();
        let snapshot_len = self.journal.len();
        let snapshot_tx = self.next_tx;

        let mut ids = Vec::with_capacity(ops.len());
        for &(from, to, amt, memo) in ops {
            match self.transfer(from, to, amt, memo) {
                Ok(id) => ids.push(id),
                Err(e) => {
                    self.accounts = snapshot_accts;
                    self.journal.truncate(snapshot_len);
                    self.next_tx = snapshot_tx;
                    return Err(format!("batch rolled back: {e}"));
                }
            }
        }
        Ok(ids)
    }

    fn total_supply(&self) -> i64 {
        self.accounts.values().map(|a| a.balance).sum()
    }
}

fn main() {
    let mut bank = Ledger::new();
    bank.open("treasury", 10_000, 0);
    bank.open("alice", 500, 100);
    bank.open("bob", 200, 0);
    let initial_supply = bank.total_supply();

    bank.transfer("treasury", "alice", 1000, "payroll").unwrap();
    bank.transfer("alice", "bob", 350, "rent").unwrap();

    let bad_batch = bank.batch(&[
        ("bob", "alice", 100, "part1"),
        ("bob", "treasury", 9999, "too much"),
    ]);
    println!("bad batch: {bad_batch:?}");

    let ok_batch = bank.batch(&[
        ("alice", "bob", 1200, "overdraft ok"),
        ("bob", "treasury", 500, "fee"),
    ]);
    println!("ok batch: {ok_batch:?}");

    assert_eq!(initial_supply, bank.total_supply());
    for (name, acc) in &bank.accounts {
        println!("{name}: balance={} txs={}", acc.balance, acc.tx_count);
    }
    println!("journal entries: {}", bank.journal.len());
}
