use super::Counter;
use std::collections::BTreeMap;

/// Which word follows which, how often.
pub struct Chain<'a> {
    next: BTreeMap<&'a str, Counter<&'a str>>,
}

/// A small generator of numbers; the same seed gives the same text.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % limit as u64) as usize
    }
}

impl<'a> Chain<'a> {
    pub fn learn(words: impl Iterator<Item = &'a str> + Clone) -> Self {
        let mut next: BTreeMap<&'a str, Counter<&'a str>> = BTreeMap::new();
        for (word, follower) in words.clone().zip(words.skip(1)) {
            next.entry(word).or_default().tally(follower, 1);
        }
        Chain { next }
    }

    pub fn after(&self, word: &str) -> Vec<(&'a str, usize)> {
        self.next.get(word).map(|c| c.top(4).into_iter().map(|r| (r.item, r.count)).collect()).unwrap_or_default()
    }

    pub fn babble(&self, start: &'a str, most: usize, seed: u64) -> Vec<&'a str> {
        let mut rng = Lcg(seed);
        let mut out = vec![start];
        while out.len() < most {
            let Some(followers) = self.next.get(out[out.len() - 1]) else { break };
            let mut pick = rng.below(followers.total());
            let chosen = followers.iter().find(|(_, n)| {
                let hit = pick < *n;
                pick = pick.saturating_sub(*n);
                hit
            });
            match chosen {
                Some((word, _)) => out.push(word),
                None => break,
            }
        }
        out
    }
}
