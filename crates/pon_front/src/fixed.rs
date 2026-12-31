//! What a `const fn` and the value of a constant may do. Rust lets them do only what it can do while compiling, and
//! this says what is not in that. Where rustc allows more than this, the error is `unsupported`.
use crate::builtin::{self as method, BY_MUT, BY_REF, BY_VALUE};
use crate::check::Checked;
use crate::parse::*;
use crate::types::*;
use crate::{diag, is_std};
use pon_ir::{Diag, SymId};

/// The first thing that cannot be there. All types are known.
/// `root`: the node that gives the value. `apart`: it has no name, so its closures would have none either.
pub fn wrong(p: &Parser, c: &Checked, tt: &Types, constant: bool, root: u32, apart: bool) -> Option<Diag> {
    let f = Look { p, c, tt, root };
    let what = if constant { "a constant" } else { "a `const fn`" };
    let closure = p.nodes.iter().position(|n| n.kind == K::Closure && apart).map(|i| (i as u32, Reason::NotHere("a closure or a function as a value".into(), Some("call the function directly or build it in a regular `fn`"))));
    let found = closure.or_else(|| (0..p.nodes.len() as u32).filter(|id| !f.is_inner(*id)).find_map(|id| f.node(id, constant).map(|r| (id, r)))).or_else(|| f.kept(constant));
    found.map(|(id, r)| {
        let n = p.nodes[id as usize];
        match r {
            Reason::Never(m) => diag("not-constant", n.start, n.end, format!("{m}, which is not possible in {what}")),
            Reason::Call(f) => diag("not-constant", n.start, n.end, format!("`{f}` is not a `const fn`, so {what} cannot call it")),
            Reason::NotHere(m, Some(help)) => diag("unsupported", n.start, n.end, format!("{m} is not supported in {what}; {help}")),
            Reason::NotHere(m, None) => diag("unsupported", n.start, n.end, format!("{m} is not supported in {what}")),
        }
    })
}

const OF_REF: &str = "this calculates with a reference, by a function of a trait; write a `*` before it";

/// Rust does not allow it either, or only Pon does not.
enum Reason { Never(String), NotHere(String, Option<&'static str>), /** This function is not a `const fn`. */ Call(String) }

struct Look<'l, 'a, 's> { p: &'l Parser<'a>, c: &'l Checked, tt: &'l Types<'s>, root: u32 }

impl Look<'_, '_, '_> {
    fn ty(&self, id: u32) -> Tv { self.c.vars.settle(self.c.tys[id as usize]) }
    /// What a closure does is no business of the function that makes it.
    fn is_inner(&self, id: u32) -> bool {
        let n = self.p.nodes[id as usize];
        // What makes a pointer or a `dyn` of the closure stands where that does, but is not in it.
        self.c.inner.iter().any(|i| {
            let c = self.p.nodes[i.node as usize];
            i.node != id && c.start <= n.start && n.end <= c.end && !(matches!(n.kind, K::Object | K::Point) && (c.start, c.end) == (n.start, n.end))
        })
    }
    /// The type without references.
    fn behind(&self, id: u32) -> Tv {
        let mut t = self.ty(id);
        while let Some(d) = self.tt.get(t).filter(|_| self.tt.is_ref(t)) { t = self.c.vars.settle(d.elem) }
        t
    }
    fn node(&self, id: u32, constant: bool) -> Option<Reason> {
        let n = self.p.nodes[id as usize];
        let never = |m: &str| Some(Reason::Never(m.into()));
        let here = |m: &str| Some(Reason::NotHere(m.into(), None));
        match n.kind {
            K::For => never("this is a `for`; write it as a `while`"),
            K::Try => never("this uses `?`; write it as a `match`"),
            K::Bin if self.is_ref(n.a) || self.is_ref(n.b) => never(OF_REF),
            K::AssignOp if self.is_ref(n.b) => never(OF_REF),
            K::Not | K::Neg if self.is_ref(n.a) => never(OF_REF),
            // The nodes of text in patterns are of no expression.
            K::Match | K::Is | K::Bind if self.p.pats.iter().any(|q| q.kind == P::Value && self.p.nodes[q.a as usize].kind == K::Str && (n.start..n.end).contains(&q.start)) => never("this compares text in a pattern"),
            K::Same if self.behind(id) != STRUCT => never("this compares with a function of a trait"),
            K::Bool if n.op == IS_DEBUG => here("`cfg!(debug_assertions)`"),
            K::Concat => never("this makes a String"),
            K::AssertCmp => never("this prints values if they differ; write `assert!(a == b)`"),
            K::Print if n.op != print::PANIC => never("this makes or prints text"),
            K::Print if n.b > 0 => here("a message with values in it"),
            K::Exit => never("this ends the program"),
            K::Invoke => never("this calls a value"),
            K::Object => here("making a `dyn`"),
            K::Make if n.op != make::NEW => never("this needs memory of its own"),
            K::Array | K::Repeat if n.op == VEC && (n.kind == K::Repeat || n.b > 0) => never("this needs memory of its own"),
            K::Return if constant => never("this is a `return`"),
            K::Part | K::Range => here("a range"),
            K::Index if !matches!(self.tt.kind(self.behind(n.a)), Some(Kind::Array | Kind::Slice)) => never("this takes an element with a function of a trait"),
            _ if id == self.c.turned => never("this turns a Vec or String into a reference to its elements with a function of a trait"),
            K::Deref if !self.tt.is_ref(self.ty(n.a)) && self.ty(n.a) != REF_STR && self.tt.boxed(self.ty(n.a)).is_none() => never("this goes through a pointer with a function of a trait"),
            K::Raw if matches!(n.op, special::ALIGN | special::SIZE_OF | special::ALIGN_OF) => None,
            K::Raw if n.op == special::PTR_CAST => if self.ty(id) == USIZE { never("this makes a number of a pointer") } else { None },
            K::Raw => here("this"),
            K::Call => self.call(self.c.calls.iter().find(|c| c.node == id).map_or(SymId(n.a), |c| c.sym)),
            K::Method if matches!(n.op, BY_VALUE | BY_REF | BY_MUT) => self.call(self.c.calls.iter().find(|c| c.node == id).map_or(SymId(self.p.extra[n.b as usize - 1]), |c| c.sym)),
            K::Method if self.is_fixed(n) => None,
            K::Method => Some(Reason::Call(method::METHODS[n.op as usize].name.into())),
            _ => None,
        }
    }
    fn is_ref(&self, id: u32) -> bool { self.tt.is_ref(self.ty(id)) }
    fn is_list(&self, id: u32) -> bool { matches!(self.tt.kind(self.behind(id)), Some(Kind::Vec | Kind::String)) }
    /// Is this method of the library `const`?
    fn is_fixed(&self, n: Node) -> bool {
        use method::*;
        match n.op {
            LEN | IS_EMPTY | AS_BYTES => true,
            FIRST | LAST | FIRST_MUT | LAST_MUT | SWAP | REVERSE | COPY_FROM => !self.is_list(n.a),
            MIN | MAX => is_float_ty(self.behind(n.a)),
            UNWRAP | EXPECT => self.tt.kind(self.behind(n.a)) == Some(Kind::Option),
            WRAPPING_ADD | WRAPPING_SUB | WRAPPING_MUL | ABS | FLOOR | CEIL | TRUNC | ROUND | AS_SLICE | AS_STR | TO_UPPER | TO_LOWER | TO_DIGIT | LEN_UTF8 | IS_WHITESPACE
            | IS_SOME | IS_NONE | IS_OK | IS_ERR | TAKE | REPLACE_VALUE | AS_REF | AS_MUT | COPIED | FROM_DIGIT | FROM_U32 => true,
            op => (IS_ASCII..=IS_ASCII_CONTROL).contains(&op) || (CHECKED_ADD..=REM_EUCLID).contains(&op),
        }
    }
    fn call(&self, sym: SymId) -> Option<Reason> {
        let name = self.tt.sigs.name(sym);
        let number = |t: &str| matches!(t, "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize");
        // Of the functions of the integers, `clamp` belongs to a trait (`Ord`).
        if is_std(sym) && (STD.contains(&name) || name.split_once("::").is_some_and(|(t, f)| number(t) && !matches!(f, "clamp" | "escape_ascii"))) { return None }
        if self.tt.sigs.function(sym).is_some_and(|f| f.fixed.is_some()) { return None }
        if is_std(sym) && is_later(name) { return Some(Reason::NotHere(format!("calling `{}`", crate::names::shown(name)).into(), None)) }
        Some(Reason::Call(name.into()))
    }

    /// Something that must be freed, or may have to be, goes away here, or could for all this knows. rustc does not
    /// allow it. So such a value must be passed on where it is made, and a variable with one must be moved, and
    /// not just in one of two branches.
    fn kept(&self, constant: bool) -> Option<(u32, Reason)> {
        let owns = |t: Tv| { let t = self.c.vars.settle(t); t >= PRIMS && self.tt.owns(&self.c.vars, t) && !self.tt.is_copy(&self.c.vars, t) };
        let nodes = &self.p.nodes;
        let typed = crate::consts::Typed { tys: &self.c.tys, vars: &self.c.vars, tt: self.tt, wraps: None };
        // The value counts, where it can be seen: nothing has to go away in a `None`.
        let has = |id: u32| owns(self.ty(id)) && crate::consts::shows_cell(self.p, typed, id);
        let mut passed = self.passed();
        if constant { self.lasts(self.root, &mut passed) }
        let gone = |id: u32| match nodes[id as usize].kind {
            K::Assign => has(nodes[id as usize].a),
            _ => !passed[id as usize] && !self.is_place(id) && has(id),
        };
        if let Some(id) = (0..nodes.len() as u32).find(|id| !self.is_inner(*id) && gone(*id)) { return Some((id, Reason::NotHere("letting go of a value that may own something".into(), Some("avoid dropping owned values such as `Vec` or `String` in constants")))) }
        // rustc takes it that something can still go away in a variable once there was a reference to it.
        let lent: Vec<u32> = nodes.iter().filter_map(|n| match n.kind {
            K::Ref | K::Match | K::Same => Some(n.a),
            K::Method if !passed[n.a as usize] => Some(n.a),
            K::Is | K::Bind => Some(n.b),
            _ => None,
        }).filter_map(|id| self.variable(id)).collect();
        let leaves = (0..nodes.len() as u32).any(|id| nodes[id as usize].kind == K::Return && !self.is_inner(id));
        for (d, v) in self.c.decls.iter().enumerate().filter(|(d, v)| owns(v.ty) && crate::consts::variable_shows(self.p, typed, *d as u32) && !self.c.inner.iter().any(|i| (i.decls.0..i.decls.1).contains(&(*d as u32)))) {
            let is_sure = |at: u32| !leaves && !nodes.iter().any(|n| {
                matches!(n.kind, K::If | K::Match | K::Loop | K::While | K::And | K::Or) && (n.start..n.end).contains(&at) && !(n.start..n.end).contains(&v.start)
            });
            if lent.contains(&(d as u32)) || !nodes.iter().enumerate().any(|(i, n)| n.kind == K::Path && n.c as usize == d && passed[i] && is_sure(n.start)) {
                let at = nodes.iter().position(|n| (n.start..n.end).contains(&v.start)).unwrap_or(nodes.len() - 1);
                return Some((at as u32, Reason::NotHere("a variable that may own something and is not moved for sure".into(), Some("move the value unconditionally or use a `Copy` type"))));
            }
        }
        None
    }
    /// For each node, does its value go on into another one, a variable, a call or the result?
    fn passed(&self) -> Vec<bool> {
        let (nodes, extra) = (&self.p.nodes, &self.p.extra);
        let mut passed = vec![false; nodes.len()];
        passed[self.root as usize] = true;
        // The checker may have put the value behind that.
        if self.c.inner.is_empty() { *passed.last_mut().unwrap() = true }
        for n in nodes.iter() {
            let mut on = |ids: &[u32]| for id in ids { if *id != NONE { passed[*id as usize] = true } };
            match n.kind {
                K::Block => on(&[n.c]),
                K::If => on(&[n.b, n.c]),
                K::Match => for i in 0..n.c { on(&[extra[(n.b + i * 3 + 2) as usize]]) },
                K::Struct => for i in 0..n.b { on(&[extra[n.a as usize + NAME + i as usize * 4 + 3]]) },
                K::Repeat => on(&[n.a]),
                K::Variant | K::Tuple | K::Array => on(&extra[n.a as usize..][..n.b as usize]),
                K::Call => on(&extra[n.b as usize..][..n.c as usize]),
                K::Method => {
                    on(&extra[n.b as usize..][..n.c as usize]);
                    if matches!(n.op, BY_VALUE | method::UNWRAP | method::EXPECT) { on(&[n.a]) }
                }
                K::Let if n.flags & WILD == 0 => on(&[n.b]),
                K::Return | K::Break => on(&[n.a]),
                _ => {}
            }
        }
        passed
    }
    /// What the value of a constant refers to stays for ever, as in `&[Vec::new()]`.
    fn lasts(&self, id: u32, passed: &mut [bool]) {
        let Some(n) = self.p.nodes.get(id as usize) else { return };
        let extra = &self.p.extra;
        match n.kind {
            K::Ref => {
                let of = whole_of(self.p, n.a);
                for id in [n.a, of] { passed[id as usize] = true; self.lasts(id, passed) }
            }
            K::Block => self.lasts(n.c, passed),
            K::If => for id in [n.b, n.c] { self.lasts(id, passed) },
            K::Match => for i in 0..n.c { self.lasts(extra[(n.b + i * 3 + 2) as usize], passed) },
            K::Struct => for i in 0..n.b { self.lasts(extra[n.a as usize + NAME + i as usize * 4 + 3], passed) },
            K::Tuple | K::Array | K::Variant => for id in &extra[n.a as usize..][..n.b as usize] { self.lasts(*id, passed) },
            _ => {}
        }
    }
    /// The variable that this is a part of.
    fn variable(&self, id: u32) -> Option<u32> {
        let n = self.p.nodes.get(id as usize)?;
        match n.kind { K::Path if n.c != NONE => Some(n.c), K::Field | K::Index => self.variable(n.a), _ => None }
    }
    fn is_place(&self, id: u32) -> bool {
        let n = self.p.nodes[id as usize];
        match n.kind { K::Path | K::Deref => true, K::Field | K::Index => self.is_place(n.a), _ => false }
    }
}

/// Functions that are `const` in Rust, but not yet here.
fn is_later(name: &str) -> bool {
    let of = name.split_once("::").map_or("", |n| n.0);
    matches!(of, "RawConst" | "RawMut" | "NonNull" | "ManuallyDrop" | "MaybeUninit")
        || matches!(name, "ptr_read" | "read_unaligned" | "read_volatile" | "ptr_write" | "write_unaligned" | "write_volatile" | "write_bytes" | "ptr_copy" | "ptr_copy_apart"
            | "ptr_swap" | "ptr_replace" | "ptr_from_ref" | "ptr_from_mut" | "from_raw_parts" | "from_raw_parts_mut" | "slice_from_ref" | "slice_from_mut" | "from_utf8_unchecked"
            | "[]::as_ptr" | "[]::as_mut_ptr" | "[]::get_unchecked" | "[]::get_unchecked_mut" | "str::as_ptr" | "Vec::as_ptr" | "Vec::as_mut_ptr" | "Option::unwrap_unchecked"
            | "mem_zeroed" | "spin_loop")
}
/// Functions of the library that are `const`, besides those of the integers.
const STD: &[&str] = &[
    "ZeroablePrimitive::is_zero",
    "range", "range_inclusive", "range_from", "range_to", "range_to_inclusive", "range_full",
    "f64::clamp", "f64::copysign", "f64::fract", "f64::from_be_bytes", "f64::from_bits", "f64::from_le_bytes", "f64::from_ne_bytes",
    "f64::is_finite", "f64::is_infinite", "f64::is_nan", "f64::is_normal", "f64::is_subnormal",
    "f64::is_sign_negative", "f64::is_sign_positive", "f64::midpoint", "f64::mul_add", "f64::recip", "f64::round_ties_even", "f64::signum",
    "f64::to_be_bytes", "f64::to_bits", "f64::to_degrees", "f64::to_le_bytes", "f64::to_ne_bytes", "f64::to_radians",
    "f32::clamp", "f32::copysign", "f32::fract", "f32::from_be_bytes", "f32::from_bits", "f32::from_le_bytes", "f32::from_ne_bytes",
    "f32::is_finite", "f32::is_infinite", "f32::is_nan", "f32::is_normal", "f32::is_subnormal",
    "f32::is_sign_negative", "f32::is_sign_positive", "f32::midpoint", "f32::mul_add", "f32::recip", "f32::round_ties_even", "f32::signum",
    "f32::to_be_bytes", "f32::to_bits", "f32::to_degrees", "f32::to_le_bytes", "f32::to_ne_bytes", "f32::to_radians",
    "char::eq_ignore_ascii_case", "char::is_digit", "char::is_lowercase", "char::is_uppercase",
    "[;]::as_slice", "[]::rotate_left", "[]::rotate_right", "[]::split_at", "[]::split_at_mut", "[]::split_first", "[]::split_first_mut", "[]::split_last",
    "VecDeque::new", "BTreeMap::new", "BTreeSet::new", "BinaryHeap::new", "LinkedList::new", "OnceCell::new", "Weak::new",
    "[]::split_last_mut", "str::eq_ignore_ascii_case", "str::is_char_boundary", "str::split_at", "Ordering::reverse", "Ordering::then", "Ordering::is_eq",
    "Ordering::is_ne", "Ordering::is_lt", "Ordering::is_le", "Ordering::is_gt", "Ordering::is_ge", "Cell::new", "Cell::get", "RefCell::new", "identity", "from_utf8", "mem_replace", "mem_swap",
    "Cell::replace", "Cell::into_inner", "Option::flatten", "Option::transpose",
    "Cell::get_mut", "Duration::abs_diff", "Duration::as_micros", "Duration::as_millis", "Duration::as_nanos", "Duration::as_secs",
    "Duration::as_secs_f32", "Duration::as_secs_f64", "Duration::checked_add", "Duration::checked_div", "Duration::checked_mul",
    "Duration::checked_sub", "Duration::is_zero", "Duration::saturating_add", "Duration::saturating_mul", "Duration::saturating_sub",
    "Duration::subsec_micros", "Duration::subsec_millis", "Duration::subsec_nanos", "NonZero::abs", "NonZero::checked_abs", "NonZero::checked_add",
    "NonZero::checked_mul", "NonZero::checked_neg", "NonZero::checked_next_power_of_two", "NonZero::checked_pow", "NonZero::count_ones",
    "NonZero::ilog10", "NonZero::ilog2", "NonZero::is_negative", "NonZero::is_positive", "NonZero::is_power_of_two", "NonZero::isqrt",
    "NonZero::leading_zeros", "NonZero::midpoint", "NonZero::saturating_abs", "NonZero::saturating_add", "NonZero::saturating_mul",
    "NonZero::saturating_neg", "NonZero::saturating_pow", "NonZero::trailing_zeros", "NonZero::unsigned_abs", "NonZero::wrapping_abs",
    "NonZero::wrapping_neg", "Option::as_mut_slice", "Option::as_slice", "RefCell::into_inner", "Result::copied", "[;]::as_mut_slice",
    "[;]::each_mut", "[;]::each_ref", "[]::as_array", "[]::as_chunks", "[]::as_chunks_mut", "[]::as_flattened", "[]::as_flattened_mut",
    "[]::as_rchunks", "[]::as_rchunks_mut", "[]::eq_ignore_ascii_case", "[]::first_chunk", "[]::first_chunk_mut", "[]::is_ascii", "[]::last_chunk",
    "[]::last_chunk_mut", "[]::split_at_checked", "[]::split_at_mut_checked", "[]::split_first_chunk", "[]::split_first_chunk_mut",
    "[]::split_last_chunk", "[]::split_last_chunk_mut", "[]::trim_ascii", "[]::trim_ascii_end", "[]::trim_ascii_start", "array_from_mut",
    "array_from_ref", "Result::flatten", "[]::as_mut_array", "char::encode_utf16", "char::make_ascii_lowercase", "char::make_ascii_uppercase", "char::is_control", "char::len_utf16", "char_from_digit", "char_from_u32", "cold_path", "discriminant", "empty",
    "f32::classify", "f32::next_down", "f32::next_up", "f64::classify", "f64::next_down", "f64::next_up", "mem_forget", "needs_drop", "align_of", "align_of_val", "size_of", "size_of_val", "slice_from_mut",
    "slice_from_ref", "str::is_ascii", "str::split_at_checked", "str::trim_ascii", "str::trim_ascii_end", "str::trim_ascii_start",
];
