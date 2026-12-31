//! Constants that are not numbers or text: they lie ready in the program.
use super::*;
use crate::consts;

impl Lower<'_, '_, '_> {
    /// Where the value at a Table node lies.
    #[inline(never)]
    pub(super) fn table(&mut self, id: u32) -> Place {
        let tree = self.p.trees[self.p.nodes[id as usize].a as usize].clone();
        self.table_of(self.c.ty(id), tree)
    }
    /// The same for an expression whose value lasts for ever if a reference to it is needed, as `flow`
    /// finds it. A number is only read if it need not have an address.
    #[inline(never)]
    pub(super) fn constant_place(&mut self, id: u32, mem: bool) -> Option<Place> {
        let t = self.c.ty(id);
        let must = self.must_last(id);
        if !must && (t < STRUCT && !mem || self.c.changed.contains(&id)) { return None }
        let wraps = Cell::new(false);
        let typed = consts::Typed { tys: &self.c.tys, vars: &self.c.vars, tt: &self.tt, wraps: Some(&wraps) };
        let Some(found) = consts::promoted(&self.p, typed, id) else { if must { self.not_kept(id) } return None };
        // Something may be moved out of one that could own memory, and that writes there.
        if !must && self.tt.owns(&self.c.vars, t) && self.borrowed != id && !self.is_referred(id) { return None }
        let tree = match found {
            Ok(tree) => tree,
            // With its type parameters, it was said to last.
            Err(bad) => { if must || self.tt.in_copy { self.p.diags.push(crate::diag("unsupported", bad.1.0, bad.1.1, format!("a reference to this would last for ever, but its value cannot be found: {}", bad.2))) } return None }
        };
        // The checks come first, wherever there are any.
        if wraps.get() {
            let first = self.new_place(t, true);
            let all = std::mem::take(&mut self.c.lasting);
            self.expr_into(id, first, t);
            self.c.lasting = all;
        }
        if self.lasting == id { self.lasting = NONE }
        if self.borrowed == id { self.borrowed = NONE }
        Some(self.table_of(t, tree))
    }
    /// Did `flow` find that this must last for ever?
    pub(super) fn must_last(&self, id: u32) -> bool {
        if self.c.lasting.is_empty() { return false }
        let n = self.p.nodes[id as usize];
        !matches!(n.kind, K::Deref | K::Object | K::Point) && self.c.lasting.binary_search(&(n.start, n.end, n.kind == K::Ref)).is_ok()
    }
    /// It does not here, which would leave a reference to what is gone.
    #[cold]
    pub(super) fn not_kept(&mut self, id: u32) {
        let n = self.p.nodes[id as usize];
        self.p.diags.push(crate::diag("unsupported", n.start, n.end, "Rust keeps this value for ever, as a reference to it is used for longer, but Tovi cannot do that here; put it into a constant, and use a reference to that".into()));
    }
    /// Does a `&` stand before this, or before a part of it?
    fn is_referred(&self, id: u32) -> bool {
        self.p.nodes.iter().filter(|n| n.kind == K::Ref).any(|n| {
            let mut of = n.a;
            while of != id && let K::Field | K::Index | K::Part | K::Deref = self.p.nodes[of as usize].kind { of = self.p.nodes[of as usize].a }
            of == id
        })
    }
    fn table_of(&mut self, t: Tv, tree: Arc<Tree>) -> Place {
        let i = self.tables.iter().position(|o| o.0 == t && matches!(&o.1, Holds::Constant(c) if *c == tree)).unwrap_or_else(|| {
            let mut table = Table::default();
            table.bytes.resize(self.layout(t).size as usize, 0);
            self.fill_table(&mut table, 0, t, &tree);
            table.links.sort_unstable();
            table.funcs.sort_unstable();
            for f in &table.funcs { self.c.callees.add(f.1); }
            self.tables.push((t, Holds::Constant(tree), table.into()));
            self.tables.len() - 1
        });
        Place::Val(self.emit(Inst::TableAddr(i as u32)), 0)
    }
    /// Write a constant of type `t` to that place in a table, and what it refers to behind all else.
    fn fill_table(&self, table: &mut Table, at: usize, t: Tv, tree: &Arc<Tree>) {
        let t = self.c.vars.settle(t);
        let put = |table: &mut Table, at: usize, v: u64, size: usize| table.bytes[at..at + size].copy_from_slice(&v.to_le_bytes()[..size]);
        if let Tree::Bits(v) = **tree && is_single(t) { return put(table, at, v, machine(t).size() as usize) }
        if let Tree::Func(sym) = **tree { return table.funcs.push((at as u32, sym)) }
        if let Tree::Bits128(v) = **tree && is_128_ty(t) { put(table, at, v as u64, 8); return put(table, at + 8, (v >> 64) as u64, 8) }
        let elem = self.tt.get(t).filter(|d| !d.kind.is_compound()).map(|d| self.c.vars.settle(d.elem));
        if t == REF_STR || self.tt.is_ref(t) {
            // The checker looks through references that are not needed.
            let mut to = match &**tree {
                Tree::Link(to) => to,
                Tree::Static(_, to) => to,
                _ => tree,
            };
            let elem = elem.filter(|_| t != REF_STR).unwrap_or(STR);
            while !self.is_reference(elem) && let Tree::Link(i) = &**to { to = i }
            let (one, len) = match (self.tt.get(elem), &**to) {
                (_, Tree::Text(s)) if elem == STR => (Layout { size: 1, align: 1, scalars: 1 }, Some(s.len() as u64)),
                (Some(d), Tree::List(v)) if d.kind == Kind::Slice => (self.layout(d.elem), Some(v.len() as u64)),
                (Some(d), Tree::Repeat(_, n)) if d.kind == Kind::Slice => (self.layout(d.elem), Some(*n)),
                (Some(d), Tree::Bytes(b)) if d.kind == Kind::Slice => (self.layout(d.elem), Some(b.len() as u64)),
                _ => (self.layout(elem), None),
            };
            if let Tree::Static(sym, _) = &**tree { table.writable.push((at as u32, *sym, one.align)) }
            let place = table.bytes.len().next_multiple_of(one.align as usize);
            table.bytes.resize(place + one.size as usize * len.unwrap_or(1) as usize, 0);
            put(table, at, place as u64, 8);
            table.links.push(at as u32);
            if let Some(n) = len { put(table, at + 8, n, 8) }
            return if let Tree::Text(s) = &**to && elem == STR { table.bytes[place..place + s.len()].copy_from_slice(s.as_bytes()) } else { self.fill_table(table, place, elem, to) };
        }
        let elem = elem.unwrap_or(UNIT);
        let size = self.layout(elem).size as usize;
        match &**tree {
            Tree::Bytes(b) => table.bytes[at..at + b.len()].copy_from_slice(b),
            Tree::List(v) => for (i, x) in v.iter().enumerate() { self.fill_table(table, at + i * size, elem, x) },
            Tree::Repeat(x, n) if size > 0 => for i in 0..*n as usize { self.fill_table(table, at + i * size, elem, x) },
            Tree::Parts(way, parts) => {
                // A Vec or String without memory.
                if matches!(self.tt.kind(t), Some(Kind::Vec | Kind::String)) { return }
                let shape = self.shape(t);
                if let Some((off, _)) = shape.mark { put(table, at + off as usize, 1, 8) }
                // A type that is only in the value of a constant may not be complete. That was noticed, and all of this is done again.
                let first = if *way == NONE { 0 } else if let Some(w) = shape.ways.get(*way as usize) { w.0 } else { debug_assert!(crate::types::was_missed()); return };
                for (part, x) in shape.parts[first as usize..].iter().zip(parts) { self.fill_table(table, at + part.off as usize, part.ty, x) }
                if *way != NONE && let Some(n) = shape.number(*way) { put(table, at + shape.tag_at.0 as usize, n, shape.tag.size() as usize) }
            }
            _ => {}
        }
    }
}
