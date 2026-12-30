//! In which order a `match` looks at its value, as rustc does it: a tree of tests, in which arms next to each other share a
//! test. That matters where the condition of an arm says no after its pattern has lent something: which of the later tests
//! read that place again decides whether the program is valid.
use super::*;
use super::taking::Spot;
use crate::check::children;
use crate::types::Kind as T;

/// A way to get to an arm, with the tests that are left for it. An arm has several if there is a `|` in its pattern.
struct Way { path: Vec<u32>, left: Vec<(u32, Spot)>, chosen: Vec<(u32, u32)> }
/// The end of a way.
#[derive(Clone)]
pub(super) struct Leaf {
    path: Vec<u32>,
    /// Where the tests for it begin that no way before it shares.
    start: u32,
    /// Where it goes on with the next ones if the condition says no.
    fail: u32,
    block: u32,
    /// The code that binds its names.
    pub entry: u32,
    /// Which part of each `|` it takes.
    pub chosen: Vec<(u32, u32)>,
}

/// What a test gives.
#[derive(Clone, Copy, PartialEq)]
enum Side { Same(u32), No }

impl Leaf {
    pub(super) fn at(entry: u32) -> Leaf { Leaf { path: vec![], start: NONE, fail: NONE, block: NONE, entry, chosen: vec![] } }
}
pub(super) struct Decided { leaves: Vec<Leaf> }
impl Decided {
    /// The ways to an arm. Each with where it goes if the condition says no: rustc lets the tests of the next way follow too, whatever is known.
    pub(super) fn ways(&self, arm: u32) -> Vec<(Leaf, Vec<u32>)> {
        let next = |i: usize| self.leaves.get(i + 1).map(|n| n.start);
        self.leaves.iter().enumerate().filter(|l| l.1.path[0] == arm).map(|(i, l)| (l.clone(), [l.fail].into_iter().chain(next(i)).collect())).collect()
    }
}

impl Flow<'_, '_, '_> {
    /// Like `place`, but something later leads to it.
    fn place_ahead(&mut self, label: u32) { self.blocks[label as usize].used = true; self.place(label) }

    /// The tests for these patterns, whose ways end at their `entry`. None if they are too many.
    pub(super) fn decide(&mut self, patterns: &[u32], s: &Spot) -> Option<Decided> {
        let ways: usize = patterns.iter().map(|p| self.ways_of(*p)).try_fold(0usize, |a, b| a.checked_add(b)).filter(|n| *n <= 256)?;
        let mut out = Decided { leaves: Vec::with_capacity(ways) };
        let list = patterns.iter().enumerate().map(|(i, p)| { let mut left = vec![]; self.tests_of(*p, s, &mut left); Way { path: vec![i as u32], left, chosen: vec![] } }).collect();
        let end = self.label();
        self.decide_among(list, vec![], end, &mut out);
        // One of them fits.
        self.place(end);
        self.end([NONE; 2]);
        out.leaves.sort_by(|a, b| a.path.cmp(&b.path));
        for i in 1..out.leaves.len() {
            let (before, next) = (out.leaves[i - 1].block, out.leaves[i].start);
            self.blocks[before as usize].to[1] = next;
        }
        Some(out)
    }
    /// How many ways there are through the `|` in it.
    fn ways_of(&self, id: u32) -> usize {
        let p = self.p.pats[id as usize];
        let (first, step) = if p.kind == P::Struct { (3, 4) } else { (0, 1) };
        let part = |i: u32| self.ways_of(self.p.extra[(p.a + first + i * step) as usize]);
        match p.kind {
            P::Bind => { let sub = self.p.extra[p.a as usize + 3]; if sub == NONE { 1 } else { self.ways_of(sub) } }
            P::Ref => self.ways_of(p.a),
            P::Or => (0..p.b).fold(0, |n, i| n.saturating_add(part(i))),
            P::Struct | P::Tuple | P::Variant | P::List => (0..p.b).fold(1, |n, i| n.saturating_mul(part(i))),
            _ => 1,
        }
    }
    /// What must be tested for a pattern, those with a `|` last.
    fn tests_of(&mut self, id: u32, s: &Spot, out: &mut Vec<(u32, Spot)>) {
        let p = self.p.pats[id as usize];
        let refs = self.c.pats[id as usize].refs;
        match p.kind {
            P::Err | P::Wild | P::Rest | P::Path => {}
            P::Bind => { let sub = self.p.extra[p.a as usize + 3]; if sub != NONE { self.tests_of(sub, s, out) } }
            P::Ref => { let s = self.follow(s, refs); self.tests_of(p.a, &s, out) }
            P::Or => out.push((id, s.clone())),
            P::Value | P::Range => { let s = self.follow(s, refs); let at = self.before_or(out); out.insert(at, (id, s)) }
            P::Tuple | P::Variant | P::Struct | P::List => {
                let s = self.follow(s, refs);
                let tests = if p.kind == P::List { self.tt.kind(s.place.ty) == Some(T::Slice) } else { p.kind != P::Tuple && p.c != NONE };
                if tests { let at = self.before_or(out); out.insert(at, (id, s)) } else { self.parts_of(id, &s, out) }
            }
        }
    }
    fn before_or(&self, list: &[(u32, Spot)]) -> usize { list.iter().position(|t| self.p.pats[t.0 as usize].kind == P::Or).unwrap_or(list.len()) }
    /// The tests for what is in a pattern, once that itself fits.
    fn parts_of(&mut self, id: u32, s: &Spot, out: &mut Vec<(u32, Spot)>) {
        let p = self.p.pats[id as usize];
        if matches!(p.kind, P::Value | P::Range) { return }
        for (i, q) in children(self.p, self.tt, &p, s.place.ty) { let s = self.inside(s, i); self.tests_of(q, &s, out) }
    }
    /// The ways that the `|` which is next in one gives.
    fn split_or(&mut self, way: Way, starts: &mut Vec<(Vec<u32>, u32)>, out: &mut Vec<Way>) {
        let (id, ref spot) = way.left[0];
        let p = self.p.pats[id as usize];
        let begun = starts.iter().position(|s| s.0 == way.path).map(|i| starts.remove(i).1);
        for i in 0..p.b {
            let mut left = vec![];
            self.tests_of(self.p.extra[(p.a + i) as usize], spot, &mut left);
            for t in &way.left[1..] { if self.p.pats[t.0 as usize].kind == P::Or { left.push(t.clone()) } else { let at = self.before_or(&left); left.insert(at, t.clone()) } }
            let (mut path, mut chosen) = (way.path.clone(), way.chosen.clone());
            path.push(i);
            chosen.push((id, i));
            if i == 0 && let Some(b) = begun { starts.push((path.clone(), b)) }
            out.push(Way { path, left, chosen });
        }
    }
    /// `starts`: where some of them have been the first already.
    fn decide_among(&mut self, mut list: Vec<Way>, mut starts: Vec<(Vec<u32>, u32)>, otherwise: u32, out: &mut Decided) {
        while !list.is_empty() {
            let here = self.label();
            self.jump(here);
            self.place_ahead(here);
            // The first place where it is the first.
            if !starts.iter().any(|s| s.0 == list[0].path) { starts.push((list[0].path.clone(), here)) }
            let Some((id, spot)) = list[0].left.first().cloned() else {
                let way = list.remove(0);
                let [entry, fail] = [0; 2].map(|_| self.label());
                let start = starts.iter().find(|s| s.0 == way.path).map_or(here, |s| s.1);
                self.end([entry, NONE]);
                out.leaves.push(Leaf { path: way.path, start, fail, block: here, entry, chosen: way.chosen });
                self.place_ahead(fail);
                continue;
            };
            // Each `|` that is next, also of those after it, up to one with more to test than that.
            let next_or = |f: &Self, w: &Way| w.left.first().is_some_and(|t| f.p.pats[t.0 as usize].kind == P::Or);
            if list.iter().any(|w| next_or(self, w)) {
                let until = list.iter().position(|w| w.left.len() > 1 && next_or(self, w)).map_or(list.len(), |i| i + 1);
                let tail = list.split_off(until);
                let mut parts = Vec::with_capacity(list.len() + 1);
                for way in std::mem::take(&mut list) { if next_or(self, &way) { self.split_or(way, &mut starts, &mut parts) } else { parts.push(way) } }
                if tail.is_empty() { list = parts; continue }
                let rest = self.label();
                let known = starts.iter().filter(|s| parts.iter().any(|w| w.path == s.0)).cloned().collect();
                self.decide_among(parts, known, rest, out);
                self.place_ahead(rest);
                list = tail;
                continue;
            }
            let p = self.p.pats[id as usize];
            if p.kind == P::List { self.read_length(&spot, (p.start, p.end)) } else { self.read(&spot, (p.start, p.end)) }
            // Those after it that this test says something about go on from there, up to the first that it says nothing about.
            let mut sides: Vec<(Side, Vec<Way>)> = vec![];
            while let Some(way) = list.first() {
                let Some(k) = way.left.iter().position(|t| t.1.place.root == spot.place.root && t.1.place.steps == spot.place.steps && self.p.pats[t.0 as usize].kind != P::Or) else { break };
                let Some((side, done)) = self.side_of(id, way.left[k].0) else { break };
                let mut way = list.remove(0);
                if done { let (id, s) = way.left.remove(k); self.parts_of(id, &s, &mut way.left) }
                match sides.iter_mut().find(|s| s.0 == side) { Some(s) => s.1.push(way), None => sides.push((side, vec![way])) }
            }
            let rest = self.label();
            for (_, ways) in sides {
                let (this, other) = (self.label(), self.label());
                self.end([this, other]);
                self.place(this);
                let known = starts.iter().filter(|s| ways.iter().any(|w| w.path == s.0)).cloned().collect();
                self.decide_among(ways, known, rest, out);
                self.place(other);
            }
            self.jump(rest);
            self.place_ahead(rest);
        }
        self.jump(otherwise);
    }
    /// What the test for the pattern `a` says about a way that needs `b` for the same place: on which side it goes on, and whether
    /// nothing is left to test for `b`.
    fn side_of(&self, a: u32, b: u32) -> Option<(Side, bool)> {
        let [p, q] = [a, b].map(|i| self.p.pats[i as usize]);
        let same = || self.p.raw(p.start, p.end) == self.p.raw(q.start, q.end);
        match (p.kind, q.kind) {
            (P::Variant | P::Struct, P::Variant | P::Struct) => Some((Side::Same(q.c), true)),
            // Numbers are compared all at once, and others one by one.
            (P::Value, P::Value) => {
                let t = self.c.ty(p.a);
                if same() { Some((Side::Same(a), true)) } else if t < PRIMS && !is_float_ty(t) { Some((Side::Same(b), true)) } else { None }
            }
            (P::Range, P::Range) if same() => Some((Side::Same(a), true)),
            (P::List, P::List) => {
                let size = |p: Pat| { let open = (0..p.b).any(|i| self.p.is_rest(self.p.extra[(p.a + i) as usize])); (p.b - open as u32, open) };
                let ((n, open), (m, other)) = (size(p), size(q));
                if !open { if n == m && !other { Some((Side::Same(0), true)) } else if n < m || !other { Some((Side::No, false)) } else { None } }
                else if n == m && other { Some((Side::Same(0), true)) } else if n <= m { Some((Side::Same(0), false)) } else if !other { Some((Side::No, false)) } else { None }
            }
            _ => None,
        }
    }
}
