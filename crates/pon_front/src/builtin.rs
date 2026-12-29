//! The methods that built-in types have: which types, what they take and give.
//! What they do is in `lower`.

/// Groups of types, as bits. A value has the methods of all its groups: a String
/// is also text, and a vector or array is also a slice.
pub const VEC: u16 = 1;
pub const STRING: u16 = 2;
pub const TEXT: u16 = 4;
pub const SLICE: u16 = 8;
pub const CHAR: u16 = 16;
pub const BYTE: u16 = 32;
pub const INT: u16 = 64;
pub const FLOAT: u16 = 128;
pub const BOOL: u16 = 256;
pub const OPTION: u16 = 512;
pub const RESULT: u16 = 1024;
pub const TUPLE: u16 = 2048;
/// The errors of `parse`.
pub const FAULTY: u16 = 4096;
/// `Option` or `Result`.
pub const HOLDER: u16 = OPTION | RESULT;
const SCALAR: u16 = CHAR | INT | FLOAT | BOOL;

/// How a method takes `self`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Takes {
    /// `&self`
    Look,
    /// `&mut self`, which waits for the arguments to be evaluated.
    Change,
    /// `&mut self` of a slice, which rustc borrows from a vector or array at once.
    ChangeSlice,
    /// `self`
    Value,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arg {
    Usize, Char, U32,
    /// The type of the elements.
    Elem,
    /// `&T` of it.
    ElemRef,
    /// `&str`
    Text,
    /// A char or `&str`.
    Pattern,
    /// `&[T]`
    Slice,
    /// `&mut Vec<T>`
    Vec,
    /// The type of the value itself.
    Same,
    /// An index, or a range of them.
    Place,
    /// A range of offsets.
    Range,
    /// Anything, and any `Option`.
    Any, AnyOption,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gives { Unit, Usize, Bool, String, Elem, Same, Vec,
    /// A part of the value: `&str`, `&[T]` or `&[u8]`.
    Text, Slice, Bytes,
    /// The error of a `Result`.
    Error,
    /// A `&mut` to the value.
    ElemMut,
    /// The same with references to what is in it, and the same without them. As `&str` or
    /// `&[T]` where there is a String or vector.
    Refs, Owned, Derefs,
    /// What was given, and `Result` with that as the error.
    Given, OrError,
    /// `Option` of these. A `Part` is a reference to an element, or to a slice for a range.
    SomeElem, SomeError, SomeSame, SomePart, SomePartMut, SomeUsize, SomeU32, SomeChar, SomeText, SomePair,
    /// `Result<usize, usize>`
    Found,
    /// `Result` of the type that `parse` is for.
    Parsed,
    /// The value, and whether that is not the true result.
    Flagged,
}

/// What the elements, or the value inside, must be able to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Needs { Nothing, Clone, Copy, Equal, Order, Text, Default,
    /// `{:?}` for the error, or for the value.
    ShowError, Show,
    /// It must not be a reference itself.
    NoRef,
}

pub struct Method { pub name: &'static str, pub on: u16, pub takes: Takes, pub args: &'static [Arg], pub gives: Gives, pub needs: Needs }

macro_rules! methods {
    ($($id:ident $name:literal $on:expr, $takes:ident [$($arg:ident)*] $gives:ident $needs:ident)*) => {
        // Not all of them are mentioned by name.
        #[allow(dead_code, non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(u8)]
        enum Number { $($id),* }
        $(#[allow(dead_code)] pub const $id: u8 = Number::$id as u8;)*
        /// `Node::op` of a Method is an index into this.
        pub static METHODS: &[Method] = &[$(Method {
            name: $name, on: $on, takes: Takes::$takes, args: &[$(Arg::$arg),*], gives: Gives::$gives, needs: Needs::$needs,
        }),*];
    };
}
methods! {
    // In the order of BinOp.
    WRAPPING_ADD "wrapping_add" INT, Value [Same] Same Nothing
    WRAPPING_SUB "wrapping_sub" INT, Value [Same] Same Nothing
    WRAPPING_MUL "wrapping_mul" INT, Value [Same] Same Nothing
    // In the order of FloatOp.
    SQRT "sqrt" FLOAT, Value [] Same Nothing
    ABS "abs" FLOAT, Value [] Same Nothing
    FLOOR "floor" FLOAT, Value [] Same Nothing
    CEIL "ceil" FLOAT, Value [] Same Nothing
    TRUNC "trunc" FLOAT, Value [] Same Nothing
    ROUND "round" FLOAT, Value [] Same Nothing
    // In the order of CFn.
    POWF "powf" FLOAT, Value [Same] Same Nothing
    SIN "sin" FLOAT, Value [] Same Nothing
    COS "cos" FLOAT, Value [] Same Nothing
    TAN "tan" FLOAT, Value [] Same Nothing
    ATAN2 "atan2" FLOAT, Value [Same] Same Nothing
    EXP "exp" FLOAT, Value [] Same Nothing
    LN "ln" FLOAT, Value [] Same Nothing
    LOG2 "log2" FLOAT, Value [] Same Nothing
    LOG10 "log10" FLOAT, Value [] Same Nothing

    CLONE "clone" VEC | STRING | TEXT | SLICE | SCALAR | HOLDER | TUPLE | FAULTY, Look [] Same Clone
    LEN "len" SLICE | TEXT, Look [] Usize Nothing
    IS_EMPTY "is_empty" SLICE | TEXT, Look [] Bool Nothing

    PUSH "push" VEC, Change [Elem] Unit Nothing
    CLEAR "clear" VEC | STRING, Change [] Unit Nothing
    TRUNCATE "truncate" VEC, Change [Usize] Unit Nothing
    RESIZE "resize" VEC, Change [Usize Elem] Unit Clone
    INSERT "insert" VEC, Change [Usize Elem] Unit Nothing
    REMOVE "remove" VEC, Change [Usize] Elem Nothing
    SWAP_REMOVE "swap_remove" VEC, Change [Usize] Elem Nothing
    APPEND "append" VEC, Change [Vec] Unit Nothing
    EXTEND "extend_from_slice" VEC, Change [Slice] Unit Clone
    AS_SLICE "as_slice" VEC, Look [] Slice Nothing

    POP "pop" VEC, Change [] SomeElem Nothing
    FIRST "first" SLICE, Look [] SomePart Nothing
    LAST "last" SLICE, Look [] SomePart Nothing
    GET "get" SLICE, Look [Place] SomePart Nothing
    FIRST_MUT "first_mut" SLICE, ChangeSlice [] SomePartMut Nothing
    LAST_MUT "last_mut" SLICE, ChangeSlice [] SomePartMut Nothing
    GET_MUT "get_mut" SLICE, ChangeSlice [Place] SomePartMut Nothing
    BINARY_SEARCH "binary_search" SLICE, Look [ElemRef] Found Order
    SWAP "swap" SLICE, ChangeSlice [Usize Usize] Unit Nothing
    REVERSE "reverse" SLICE, ChangeSlice [] Unit Nothing
    SORT "sort" SLICE, ChangeSlice [] Unit Order
    SORT_UNSTABLE "sort_unstable" SLICE, ChangeSlice [] Unit Order
    FILL "fill" SLICE, ChangeSlice [Elem] Unit Clone
    COPY_FROM "copy_from_slice" SLICE, ChangeSlice [Slice] Unit Copy
    HAS "contains" SLICE, Look [ElemRef] Bool Equal
    BEGINS "starts_with" SLICE, Look [Slice] Bool Equal
    ENDS "ends_with" SLICE, Look [Slice] Bool Equal
    TO_VEC "to_vec" SLICE, Look [] Vec Clone
    CONCAT "concat" SLICE, Look [] String Text
    JOIN "join" SLICE, Look [Text] String Text

    PUSH_CHAR "push" STRING, Change [Char] Unit Nothing
    PUSH_STR "push_str" STRING, Change [Text] Unit Nothing
    CUT "truncate" STRING, Change [Usize] Unit Nothing
    INSERT_CHAR "insert" STRING, Change [Usize Char] Unit Nothing
    INSERT_STR "insert_str" STRING, Change [Usize Text] Unit Nothing
    AS_STR "as_str" STRING, Look [] Text Nothing

    TO_STRING "to_string" TEXT | SCALAR | FAULTY, Look [] String Nothing
    TO_OWNED "to_owned" TEXT, Look [] String Nothing
    CONTAINS "contains" TEXT, Look [Pattern] Bool Nothing
    STARTS_WITH "starts_with" TEXT, Look [Pattern] Bool Nothing
    ENDS_WITH "ends_with" TEXT, Look [Pattern] Bool Nothing
    TRIM "trim" TEXT, Look [] Text Nothing
    TRIM_START "trim_start" TEXT, Look [] Text Nothing
    TRIM_END "trim_end" TEXT, Look [] Text Nothing
    REPEAT "repeat" TEXT, Look [Usize] String Nothing
    REPLACE "replace" TEXT, Look [Pattern Text] String Nothing
    TEXT_UPPER "to_ascii_uppercase" TEXT, Look [] String Nothing
    TEXT_LOWER "to_ascii_lowercase" TEXT, Look [] String Nothing
    AS_BYTES "as_bytes" TEXT, Look [] Bytes Nothing
    FIND "find" TEXT, Look [Pattern] SomeUsize Nothing
    RFIND "rfind" TEXT, Look [Pattern] SomeUsize Nothing
    SPLIT_ONCE "split_once" TEXT, Look [Pattern] SomePair Nothing
    RSPLIT_ONCE "rsplit_once" TEXT, Look [Pattern] SomePair Nothing
    STRIP_PREFIX "strip_prefix" TEXT, Look [Pattern] SomeText Nothing
    STRIP_SUFFIX "strip_suffix" TEXT, Look [Pattern] SomeText Nothing
    TEXT_GET "get" TEXT, Look [Range] SomeText Nothing
    PARSE "parse" TEXT, Look [] Parsed Nothing
    // What `chars()` of a text can do.
    FIRST_CHAR "next" 0, Look [] SomeChar Nothing
    LAST_CHAR "last" 0, Look [] SomeChar Nothing
    NTH_CHAR "nth" 0, Look [Usize] SomeChar Nothing
    COUNT_CHARS "count" 0, Look [] Usize Nothing

    TO_UPPER "to_ascii_uppercase" CHAR | BYTE, Look [] Same Nothing
    TO_LOWER "to_ascii_lowercase" CHAR | BYTE, Look [] Same Nothing
    TO_DIGIT "to_digit" CHAR, Value [U32] SomeU32 Nothing
    // Functions of `char`.
    FROM_DIGIT "from_digit" 0, Value [U32] SomeChar Nothing
    FROM_U32 "from_u32" 0, Value [] SomeChar Nothing
    LEN_UTF8 "len_utf8" CHAR, Look [] Usize Nothing
    // In the order of the functions in the library, from its `is_ascii` on.
    IS_ASCII "is_ascii" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_DIGIT "is_ascii_digit" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_UPPERCASE "is_ascii_uppercase" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_LOWERCASE "is_ascii_lowercase" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_ALPHABETIC "is_ascii_alphabetic" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_ALPHANUMERIC "is_ascii_alphanumeric" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_HEXDIGIT "is_ascii_hexdigit" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_WHITESPACE "is_ascii_whitespace" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_PUNCTUATION "is_ascii_punctuation" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_GRAPHIC "is_ascii_graphic" CHAR | BYTE, Look [] Bool Nothing
    IS_ASCII_CONTROL "is_ascii_control" CHAR | BYTE, Look [] Bool Nothing
    IS_WHITESPACE "is_whitespace" CHAR, Look [] Bool Nothing
    IS_ALPHABETIC "is_alphabetic" CHAR, Look [] Bool Nothing
    IS_NUMERIC "is_numeric" CHAR, Look [] Bool Nothing
    IS_ALPHANUMERIC "is_alphanumeric" CHAR, Look [] Bool Nothing

    CHECKED_ADD "checked_add" INT, Value [Same] SomeSame Nothing
    CHECKED_SUB "checked_sub" INT, Value [Same] SomeSame Nothing
    CHECKED_MUL "checked_mul" INT, Value [Same] SomeSame Nothing
    CHECKED_DIV "checked_div" INT, Value [Same] SomeSame Nothing
    CHECKED_REM "checked_rem" INT, Value [Same] SomeSame Nothing
    CHECKED_NEG "checked_neg" INT, Value [] SomeSame Nothing
    CHECKED_POW "checked_pow" INT, Value [U32] SomeSame Nothing
    OVERFLOWING_ADD "overflowing_add" INT, Value [Same] Flagged Nothing
    OVERFLOWING_SUB "overflowing_sub" INT, Value [Same] Flagged Nothing
    OVERFLOWING_MUL "overflowing_mul" INT, Value [Same] Flagged Nothing
    SATURATING_ADD "saturating_add" INT, Value [Same] Same Nothing
    SATURATING_SUB "saturating_sub" INT, Value [Same] Same Nothing
    SATURATING_MUL "saturating_mul" INT, Value [Same] Same Nothing
    SATURATING_POW "saturating_pow" INT, Value [U32] Same Nothing
    WRAPPING_POW "wrapping_pow" INT, Value [U32] Same Nothing
    POW "pow" INT, Value [U32] Same Nothing
    INT_ABS "abs" INT, Value [] Same Nothing
    REM_EUCLID "rem_euclid" INT, Value [Same] Same Nothing
    MIN "min" INT | CHAR | FLOAT, Value [Same] Same Nothing
    MAX "max" INT | CHAR | FLOAT, Value [Same] Same Nothing

    IS_SOME "is_some" OPTION, Look [] Bool Nothing
    IS_NONE "is_none" OPTION, Look [] Bool Nothing
    IS_OK "is_ok" RESULT, Look [] Bool Nothing
    IS_ERR "is_err" RESULT, Look [] Bool Nothing
    UNWRAP "unwrap" HOLDER, Value [] Elem ShowError
    EXPECT "expect" HOLDER, Value [Text] Elem ShowError
    UNWRAP_ERR "unwrap_err" RESULT, Value [] Error Show
    EXPECT_ERR "expect_err" RESULT, Value [Text] Error Show
    UNWRAP_OR "unwrap_or" HOLDER, Value [Elem] Elem Nothing
    UNWRAP_OR_DEFAULT "unwrap_or_default" HOLDER, Value [] Elem Default
    TAKE "take" OPTION, Change [] Same Nothing
    REPLACE_VALUE "replace" OPTION, Change [Elem] Same Nothing
    INSERT_VALUE "insert" OPTION, Change [Elem] ElemMut Nothing
    AS_REF "as_ref" HOLDER, Look [] Refs NoRef
    AS_MUT "as_mut" HOLDER, Change [] Refs NoRef
    AS_DEREF "as_deref" OPTION, Look [] Derefs Nothing
    COPIED "copied" OPTION, Value [] Owned Copy
    CLONED "cloned" OPTION, Value [] Owned Clone
    OK_OR "ok_or" OPTION, Value [Any] OrError Nothing
    OR "or" OPTION, Value [Same] Same Nothing
    XOR "xor" OPTION, Value [Same] Same Nothing
    AND "and" OPTION, Value [AnyOption] Given Nothing
    OK "ok" RESULT, Value [] SomeElem Nothing
    ERR "err" RESULT, Value [] SomeError Nothing
}
/// Methods below this wrap.
pub const WRAPPING: u8 = SQRT;

/// A function of the program, by how it takes `self`.
pub const BY_VALUE: u8 = 253;
pub const BY_REF: u8 = 254;
pub const BY_MUT: u8 = 255;

/// The number of a method that a value in these groups has.
pub fn find(name: &[u8], groups: u16) -> Option<u8> {
    METHODS.iter().position(|m| m.on & groups != 0 && m.name.as_bytes() == name).map(|i| i as u8)
}

/// Methods that only the head of a `for` can have.
pub const LOOPED: [&str; 12] = [
    "iter", "iter_mut", "into_iter", "chars", "char_indices", "bytes", "split", "split_whitespace", "lines", "enumerate", "rev", "step_by",
];

/// Methods that Rust has and Pon has not, and what to do about it.
pub fn missing(name: &str, groups: u16) -> Option<&'static str> {
    if groups & HOLDER != 0 {
        return Some(match name {
            "map" | "map_err" | "and_then" | "or_else" | "unwrap_or_else" | "map_or" | "map_or_else" | "ok_or_else" | "filter" | "is_some_and" | "is_ok_and"
            | "is_none_or" | "inspect" | "get_or_insert_with" | "take_if" => "takes a closure, which is not supported yet; use `match` or `if let`",
            "iter" | "iter_mut" | "into_iter" | "flatten" | "transpose" | "zip" | "unzip" | "get_or_insert" | "as_deref_mut" | "and" | "or" | "is_none" => "is not supported here; use `match`",
            _ => return None,
        });
    }
    Some(match name {
        "map" | "filter" | "fold" | "sum" | "product" | "collect" | "zip" | "any" | "all" | "count" | "min" | "max" | "for_each" | "take" | "skip" | "next" | "position"
        | "min_by" | "max_by" | "windows" | "chunks" | "sort_by" | "sort_by_key" | "retain" | "extend" | "drain" | "dedup" | "split_first" | "split_last" | "split_at"
        | "binary_search_by" | "binary_search_by_key" => "is not supported; write a loop",
        "capacity" | "reserve" | "shrink_to_fit" | "as_ptr" | "leak" => "is not supported, because it is about how memory is managed; leave it out",
        "to_uppercase" | "to_lowercase" => "is not supported; use the `to_ascii_` form",
        _ => return None,
    })
}
