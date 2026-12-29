//! The library: functions that compiled programs need besides their own, written
//! in Pon (`library.pon`) and compiled like any other when one is asked for.
use crate::types::*;
use crate::{Item, Lowered, Sigs, lower_fn, scan};
use pon_ir::{CFn, SymId, Ty};
use std::sync::OnceLock;

/// What the library can do beyond the language.
#[derive(Clone, Copy)]
pub enum Do {
    Load(Ty),
    Store(Ty),
    C(CFn),
    /// Append a literal to a String.
    Say,
    /// Panic with a literal.
    Stop,
    /// Address of a line of `TABLES`.
    Table(usize),
    /// Write the text of an f64, or its `{:?}`, and give its length.
    Format(bool),
}
pub struct Raw { pub name: &'static str, pub args: &'static [Tv], pub ret: Tv, pub what: Do }

const I64: Tv = 4;
macro_rules! memory {
    ($($ty:ident $tv:expr, $load:literal $store:literal)*) => {
        &[
            $(Raw { name: $load, args: &[USIZE], ret: $tv, what: Do::Load(Ty::$ty) },
              Raw { name: $store, args: &[USIZE, $tv], ret: UNIT, what: Do::Store(Ty::$ty) },)*
            Raw { name: "malloc", args: &[USIZE], ret: USIZE, what: Do::C(CFn::Malloc) },
            Raw { name: "realloc", args: &[USIZE, USIZE], ret: USIZE, what: Do::C(CFn::Realloc) },
            Raw { name: "free", args: &[USIZE], ret: UNIT, what: Do::C(CFn::Free) },
            Raw { name: "memcpy", args: &[USIZE, USIZE, USIZE], ret: UNIT, what: Do::C(CFn::Memcpy) },
            Raw { name: "memmove", args: &[USIZE, USIZE, USIZE], ret: UNIT, what: Do::C(CFn::Memmove) },
            Raw { name: "memset", args: &[USIZE, I32, USIZE], ret: UNIT, what: Do::C(CFn::Memset) },
            Raw { name: "memcmp", args: &[USIZE, USIZE, USIZE], ret: I32, what: Do::C(CFn::Memcmp) },
            Raw { name: "say", args: &[USIZE, REF_STR], ret: UNIT, what: Do::Say },
            Raw { name: "stop", args: &[REF_STR], ret: NEVER, what: Do::Stop },
            Raw { name: "alphabetic", args: &[], ret: USIZE, what: Do::Table(0) },
            Raw { name: "numeric", args: &[], ret: USIZE, what: Do::Table(1) },
            Raw { name: "unprintable", args: &[], ret: USIZE, what: Do::Table(2) },
            Raw { name: "format_f64", args: &[F64, USIZE], ret: USIZE, what: Do::Format(false) },
            Raw { name: "strtod", args: &[USIZE, USIZE], ret: F64, what: Do::C(CFn::Strtod) },
            Raw { name: "debug_f64", args: &[F64, USIZE], ret: USIZE, what: Do::Format(true) },
        ]
    };
}
/// `Node::op` of a Raw is an index into this.
pub static RAW: &[Raw] = memory! {
    Bool BOOL, "load_bool" "store_bool"
    I8 7, "load_i8" "store_i8"
    U8 U8, "load_u8" "store_u8"
    I16 9, "load_i16" "store_i16"
    U16 10, "load_u16" "store_u16"
    I32 I32, "load_i32" "store_i32"
    U32 3, "load_u32" "store_u32"
    I64 I64, "load_i64" "store_i64"
    U64 5, "load_u64" "store_u64"
    Usize USIZE, "load_usize" "store_usize"
};

/// Sets of characters, each a line; see `in_table`.
pub const TABLES: &str = include_str!("tables.txt");

macro_rules! functions {
    ($($id:ident)*) => {
        #[allow(non_camel_case_types)]
        #[repr(u32)]
        enum Number { $($id),* }
        /// The functions, by what the source calls them.
        #[allow(non_upper_case_globals)]
        pub mod f { $(#[allow(dead_code)] pub const $id: super::SymId = super::SymId(super::Number::$id as u32);)* }
        const NAMES: &[&str] = &[$(stringify!($id)),*];
    };
}
// In the order of the source.
functions! {
    grown doubled resize lengthen overflow no_memory reserve fresh copy_of free_all forget copy_all
    char_len encode encode_long decode before to_upper to_lower
    is_ascii is_digit is_upper is_lower is_letter is_letter_or_digit is_hex is_ascii_white is_punctuation is_graphic is_control
    is_white is_alphabetic is_numeric is_alphanumeric entry in_table
    same_bytes copy_bytes find_byte same_text order_text starts_with ends_with bad_cut find after_match trim_start trim_end word_end line_size line_text
    splits_char count_chars first_chars
    room put put_char put_many shorten gap join repeat replace upper_text lower_text
    put_bool put_i64 put_u64 put_f64 put_f64_debug put_radix put_plus pad zeros put_escaped put_debug put_debug_char
    first_char last_char nth_char is_char digit digit_char rfind parse_int digits_end parse_f64 is_named parse_bool parse_char put_fault
    product_fits signed_product_fits power power_fits smaller larger
    begin assert_open assert_ints assert_uints index_message lengths_message range_message cut_message
    sort_texts text_below swap_texts
    sort_bool sort_i8 sort_u8 sort_i16 sort_u16 sort_i32 sort_u32 sort_i64 sort_u64 sort_usize
}

/// The function that sorts numbers of this type.
pub fn sort(ty: Ty) -> SymId {
    match ty {
        Ty::I8 => f::sort_i8, Ty::U8 => f::sort_u8, Ty::I16 => f::sort_i16, Ty::U16 => f::sort_u16, Ty::I32 => f::sort_i32, Ty::U32 => f::sort_u32,
        Ty::I64 => f::sort_i64, Ty::U64 => f::sort_u64, Ty::Usize => f::sort_usize, _ => f::sort_bool,
    }
}

struct Library { src: &'static str, items: Vec<Item>, sigs: Sigs }

fn library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let src = include_str!("library.pon");
        let mut sigs = Sigs::for_library();
        let items = scan(src).unwrap_or_default();
        for i in &items {
            let s = sigs.intern(&i.name);
            sigs.set(s, Some(i.sig.clone()));
        }
        for n in &NAMES[items.len()..] { sigs.intern(n); }
        Library { src, items, sigs }
    })
}

pub fn name(sym: SymId) -> &'static str { NAMES.get(sym.0 as usize).unwrap_or(&"") }

pub fn function(sym: SymId) -> Option<Lowered> {
    let l = library();
    if let Some(i) = l.items.get(sym.0 as usize) { return lower_fn(&l.src[i.start as usize..i.end as usize], i, &l.sigs).ok() }
    let ty = name(sym).strip_prefix("sort_")?;
    let size = match ty { "bool" | "i8" | "u8" => "1", "i16" | "u16" => "2", "i32" | "u32" => "4", _ => "8" };
    let top = if ty.starts_with('i') { "128" } else { "0" };
    let src = include_str!("sort.pon").replace("_T", &format!("_{ty}")).replace("SIZE", size).replace("TOP", top);
    let items = scan(&src).ok()?;
    let i = items.first()?;
    lower_fn(&src[i.start as usize..i.end as usize], i, &l.sigs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_it_compiles() {
        let l = library();
        let names: Vec<&str> = l.items.iter().map(|i| &*i.name).collect();
        assert_eq!(names, NAMES[..f::sort_bool.0 as usize]);
        assert!(NAMES.len() <= crate::LIBRARY as usize);
        for (k, n) in NAMES.iter().enumerate() {
            let sym = SymId(k as u32);
            assert!(function(sym).is_some_and(|f| f.ir.sym == sym), "{n}: {:?}", l.items.get(k).map(|i| lower_fn(&l.src[i.start as usize..i.end as usize], i, &l.sigs).err()));
        }
        // The methods that ask about a character find their function by its position.
        let count = crate::builtin::METHODS.iter().filter(|m| m.name.starts_with("is_") && m.on & crate::builtin::CHAR != 0).count();
        assert_eq!((f::is_ascii.0 + count as u32, name(f::is_ascii)), (f::entry.0, "is_ascii"));
    }

    /// The tables say the same as Rust. If a new version of Unicode changes that, the
    /// lines printed here replace those in `tables.txt`.
    #[test]
    fn tables_match_rust() {
        let table = |has: &dyn Fn(char) -> bool| {
            let (mut ends, mut on) = (vec![], false);
            for i in 0..0x110000 {
                if let Some(c) = char::from_u32(i) && has(c) != on { on = !on; ends.push(i) }
            }
            ends.insert(0, ends.len() as u32);
            ends.iter().flat_map(|n| [18, 12, 6, 0].map(|k| char::from((n >> k & 63) as u8 + 48))).collect::<String>()
        };
        let want = [table(&|c| c.is_alphabetic()), table(&|c| c.is_numeric()), table(&|c| format!("{c:?}").starts_with("'\\u"))].join("\n");
        assert!(TABLES.trim_end() == want, "tables.txt should be\n{want}");
    }
}
