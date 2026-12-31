//! Number theory: a bit set sieve, Miller-Rabin for 64-bit numbers, Pollard rho factoring, modular tools.
use std::collections::BTreeMap;

struct BitSet {
    words: Vec<u64>,
    len: usize,
}

impl BitSet {
    fn filled(len: usize) -> Self {
        let mut words = vec![u64::MAX; len.div_ceil(64)];
        if len % 64 != 0 {
            *words.last_mut().unwrap() = (1u64 << (len % 64)) - 1;
        }
        BitSet { words, len }
    }

    fn get(&self, i: usize) -> bool {
        self.words[i / 64] >> (i % 64) & 1 == 1
    }

    fn clear(&mut self, i: usize) {
        self.words[i / 64] &= !(1 << (i % 64));
    }

    fn count(&self) -> u32 {
        self.words.iter().map(|w| w.count_ones()).sum()
    }

    fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(index, &word)| {
            let mut rest = word;
            std::iter::from_fn(move || {
                if rest == 0 {
                    return None;
                }
                let bit = rest.trailing_zeros() as usize;
                rest &= rest - 1;
                Some(index * 64 + bit)
            })
        })
    }
}

fn sieve(limit: usize) -> BitSet {
    let mut is_prime = BitSet::filled(limit + 1);
    is_prime.clear(0);
    if limit >= 1 {
        is_prime.clear(1);
    }
    let mut i = 2;
    while i * i <= limit {
        if is_prime.get(i) {
            for multiple in (i * i..=limit).step_by(i) {
                is_prime.clear(multiple);
            }
        }
        i += 1;
    }
    is_prime
}

fn mul_mod(a: u64, b: u64, m: u64) -> u64 {
    (a as u128 * b as u128 % m as u128) as u64
}

fn pow_mod(mut base: u64, mut exp: u64, m: u64) -> u64 {
    let mut result = 1 % m;
    base %= m;
    while exp > 0 {
        if exp & 1 == 1 {
            result = mul_mod(result, base, m);
        }
        base = mul_mod(base, base, m);
        exp >>= 1;
    }
    result
}

/// Deterministic for every u64 with these witnesses.
fn is_prime(n: u64) -> bool {
    const WITNESSES: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    if n < 2 {
        return false;
    }
    for p in WITNESSES {
        if n % p == 0 {
            return n == p;
        }
    }
    let s = (n - 1).trailing_zeros();
    let d = (n - 1) >> s;
    'witness: for a in WITNESSES {
        let mut x = pow_mod(a, d, n);
        if x == 1 || x == n - 1 {
            continue;
        }
        for _ in 1..s {
            x = mul_mod(x, x, n);
            if x == n - 1 {
                continue 'witness;
            }
        }
        return false;
    }
    true
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn pollard_rho(n: u64) -> u64 {
    if n % 2 == 0 {
        return 2;
    }
    for c in 1.. {
        let step = |x: u64| (mul_mod(x, x, n) + c) % n;
        let (mut slow, mut fast, mut divisor) = (2, 2, 1);
        while divisor == 1 {
            slow = step(slow);
            fast = step(step(fast));
            divisor = gcd(slow.abs_diff(fast), n);
        }
        if divisor != n {
            return divisor;
        }
    }
    unreachable!()
}

fn factorize(n: u64) -> BTreeMap<u64, u32> {
    fn go(n: u64, factors: &mut BTreeMap<u64, u32>) {
        if n == 1 {
            return;
        }
        if is_prime(n) {
            *factors.entry(n).or_insert(0) += 1;
            return;
        }
        let d = pollard_rho(n);
        go(d, factors);
        go(n / d, factors);
    }
    let mut factors = BTreeMap::new();
    go(n, &mut factors);
    factors
}

fn show_factors(factors: &BTreeMap<u64, u32>) -> String {
    let superscript = |e: u32| e.to_string().chars().map(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().nth(c as usize - '0' as usize).unwrap()).collect::<String>();
    factors
        .iter()
        .map(|(p, &e)| if e == 1 { p.to_string() } else { format!("{p}{}", superscript(e)) })
        .collect::<Vec<_>>()
        .join(" × ")
}

fn totient(n: u64) -> u64 {
    factorize(n).keys().fold(n, |acc, p| acc / p * (p - 1))
}

fn divisor_count(n: u64) -> u64 {
    factorize(n).values().map(|&e| e as u64 + 1).product()
}

/// Extended Euclid: returns (g, x, y) with a*x + b*y = g.
fn extended_gcd(a: i128, b: i128) -> (i128, i128, i128) {
    if b == 0 {
        (a, 1, 0)
    } else {
        let (g, x, y) = extended_gcd(b, a % b);
        (g, y, x - a / b * y)
    }
}

fn mod_inverse(a: u64, m: u64) -> Option<u64> {
    let (g, x, _) = extended_gcd(a as i128, m as i128);
    (g == 1).then(|| x.rem_euclid(m as i128) as u64)
}

/// Solves x = r_i (mod m_i) for pairwise coprime moduli.
fn chinese_remainder(congruences: &[(u64, u64)]) -> Option<(u64, u64)> {
    congruences.iter().try_fold((0u64, 1u64), |(x, m), &(r, n)| {
        let inverse = mod_inverse(m % n, n)?;
        let k = mul_mod((r + n - x % n) % n, inverse, n);
        Some((x.checked_add(m.checked_mul(k)?)?, m.checked_mul(n)?))
    })
}

fn main() {
    let limit = 1_000_000;
    let primes = sieve(limit);
    println!("primes up to {limit}: {}", primes.count());
    println!("first: {:?}", primes.ones().take(15).collect::<Vec<_>>());
    println!("last: {:?}", primes.ones().skip(primes.count() as usize - 3).collect::<Vec<_>>());
    let (gap, after) = primes.ones().zip(primes.ones().skip(1)).map(|(a, b)| (b - a, a)).max().unwrap();
    println!("largest gap: {gap} after {after}");
    let twins = primes.ones().zip(primes.ones().skip(1)).filter(|(a, b)| b - a == 2).count();
    println!("twin pairs: {twins}; bits kept in {} words for {} numbers", primes.words.len(), primes.len);
    let disagree = (0..20_000u64).filter(|&n| is_prime(n) != primes.get(n as usize)).count();
    println!("miller-rabin disagrees with the sieve {disagree} times below 20000");

    for n in [2u64, 561, 7919, 1_000_000_007, 4_294_967_297, 999_999_999_989, 18_446_744_073_709_551_557, u64::MAX] {
        println!("{n} is {}prime", if is_prime(n) { "" } else { "not " });
    }
    for n in [360, 97, 1_000_000_007 * 998_244_353, 600_851_475_143, 2u64.pow(40) - 1, 4_294_967_297, u64::MAX, 9_223_372_036_854_775_783 * 2] {
        let factors = factorize(n);
        let product: u64 = factors.iter().map(|(p, e)| p.pow(*e)).product();
        assert_eq!(product, n);
        println!("{n} = {} (phi {}, {} divisors)", show_factors(&factors), totient(n), divisor_count(n));
    }
    println!("3^-1 mod 11 = {:?}, 6^-1 mod 9 = {:?}", mod_inverse(3, 11), mod_inverse(6, 9));
    println!("2^1000 mod 1e9+7 = {}", pow_mod(2, 1000, 1_000_000_007));
    println!("fermat: 5^(p-1) mod p = {} for p = 2^61-1", pow_mod(5, (1 << 61) - 2, (1 << 61) - 1));
    println!("crt: {:?}", chinese_remainder(&[(2, 3), (3, 5), (2, 7)]));
    println!("crt: {:?}", chinese_remainder(&[(1, 4), (3, 6)]));
    println!("crt: {:?}", chinese_remainder(&[(123456, 1_000_003), (654321, 998_244_353)]));
    println!("crt: {:?}", chinese_remainder(&[(123456, 1_000_003), (654321, 998_244_353), (42, 1_000_000_007)]));
    let (g, x, y) = extended_gcd(240, 46);
    println!("gcd(240, 46) = {g} = 240*{x} + 46*{y}");
    let perfect: Vec<u64> = (2..10_000).filter(|&n| (1..n).filter(|d| n % d == 0).sum::<u64>() == n).collect();
    println!("perfect numbers: {perfect:?}");
    let goldbach = (4..=2000usize).step_by(2).map(|n| primes.ones().take_while(|&p| p <= n / 2).filter(|&p| primes.get(n - p)).count()).min();
    println!("fewest Goldbach pairs for even numbers up to 2000: {goldbach:?}");
}
