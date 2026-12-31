//! A library signature already contains the types and bounds. Keep the
//! missing source positions so a copy can resume at the opening brace.
use super::*;
use crate::{item, lex, parse};

#[derive(PartialEq)]
struct Parameter {
    name: (u32, u32), hash: u32, ty_at: (u32, u32),
    mutable: bool, wild: bool, apart: bool,
}
codec_struct!(Parameter { name, hash, ty_at, mutable, wild, apart });

#[derive(PartialEq)]
struct Positions {
    name: (u32, u32), hash: u32, params: Vec<Parameter>, ret_at: (u32, u32),
    line: u32, brace: u32, previous: u32, lines: Vec<u32>,
}
codec_struct!(Positions { name, hash, params, ret_at, line, brace, previous, lines });

pub(crate) struct Header {
    pub(crate) h: item::Header<'static>,
    body: OnceLock<Option<Box<parse::Body>>>,
    pub(crate) sig: &'static FnSig,
    line: u32, brace: u32, previous: u32, lines: Vec<u32>,
}

pub(super) fn prepare(sig: &Sig, name: &str, sigs: &Sigs, enc: &mut Enc, data: &mut Vec<u8>) -> Option<(u32, u32)> {
    let Sig::Fn(f @ FnSig { body: Some(body), fixed: None, .. }) = sig else { return None };
    if body.text.ends_with(';') { return None }
    let name = format!("::{name}");
    let (mut p, start, _, line) = crate::begin(&body.text, &name, sig, sigs);
    if start != Some(item::Start::Fn) { return None }
    let mut h = item::Header { scope: p.scope, ..Default::default() };
    item::header(&mut p.lx, &mut p.diags, &mut h);
    if !p.diags.is_empty() || p.lx.tok != lex::T::LBrace || h.sig() != (FnSig { body: None, ..f.clone() }) { return None }
    let params = h.params.into_iter().map(|p| Parameter {
        name: p.name, hash: p.hash, ty_at: p.ty_at, mutable: p.mutable, wild: p.wild, apart: p.apart,
    }).collect();
    let pos = Positions {
        name: h.name, hash: h.hash, params, ret_at: h.ret_at,
        line, brace: p.lx.start, previous: p.lx.prev_end, lines: p.lx.lines.to_vec(),
    };
    encode_verified(enc, &pos, data)
}

impl PreLib {
    pub(crate) fn header(&'static self, of: SymId) -> Option<&'static Header> {
        let i = of.0.wrapping_sub(STD) as usize;
        let s = self.syms.get(i)?;
        if s.head_len == 0 { return None }
        let Sig::Fn(f) = self.sig(i)? else { return None };
        Some(self.headers[i].get_or_init(|| {
            let pos: Positions = self.decode_at(self.plan_blob, s.head_off, s.head_len).expect("verified library header");
            let params = pos.params.into_iter().zip(&f.params).map(|(q, ty)| item::Param {
                name: q.name, hash: q.hash, ty: ty.clone(), ty_at: q.ty_at,
                mutable: q.mutable, wild: q.wild, apart: q.apart,
            }).collect();
            let h = item::Header {
                name: pos.name, hash: pos.hash, params, ret: f.ret.clone(), ret_at: pos.ret_at,
                has_self: f.has_self, ..Default::default()
            };
            Box::new(Header { h, body: OnceLock::new(), sig: f, line: pos.line, brace: pos.brace, previous: pos.previous, lines: pos.lines })
        }))
    }
}

impl Header {
    pub(crate) fn begin<'t>(&self, src: &'t str, name: &'t str, marked: bool) -> (parse::Parser<'t>, u32) {
        let owner = Some(crate::owner(name)).filter(|o| !o.is_empty());
        let mut p = parse::Parser::new(src, owner);
        p.lx.marked = marked;
        if let Some(g) = &self.sig.generics {
            if let Some(a) = &g.around {
                p.scope.this = Some(a.this.clone());
                p.scope.of = a.of.clone();
            }
            // After parsing, the checker consults only the owner, Self and
            // the enclosing trait. Type parameters are already numbered.
            if marked || !matches!(self.body.get(), Some(Some(_))) { p.scope.gen_ = (**g).clone() }
        }
        p.lx.lines.extend_from_slice(&self.lines);
        p.lx.nl = self.lines.len() as u32;
        p.lx.pos = self.brace as usize;
        p.lx.end = self.previous;
        p.lx.next();
        (p, self.line)
    }

    pub(crate) fn parse_body(&self, p: &mut parse::Parser) -> u32 {
        // Only generic library bodies recur within a program. The parser
        // reads their library scope, independent of user modules and impls.
        if p.lx.marked || self.sig.generics.is_none() { return crate::parse_body(p, &self.h, false) }
        if let Some(Some(saved)) = self.body.get() { return saved.load(p) }
        let root = crate::parse_body(p, &self.h, false);
        self.body.get_or_init(|| parse::Body::save(p, root));
        root
    }
}
