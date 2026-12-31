# Pon design, version 0.4

Pon is a language for AI agents. It looks like Rust, and gives an answer almost
instantly after an edit.

## Rules that decide everything else

1. **Every accepted Pon program is a valid Rust program with the same meaning.**
   Pon behaves like a rustc debug build: same stdout, exit code 101 on a panic.
   With `--release` it behaves like `rustc -O`: arithmetic wraps instead of
   panicking on overflow, and nothing else changes.
   Pon may reject Rust it does not support, with a clear message, but must never
   run it differently.
   A panic runs observable destructors, including the flush of a `BufWriter`.
   One order is not the same: where an iterator passes over several items at once (`skip`, `nth`, `step_by`, also from the
   back), those whose `drop` can be seen may go in another order among themselves.
2. **Targets on an Apple M4:** under 10 ms from a one-function edit to a result,
   and under 100 ms for a full build of 3,000 functions (27,000 lines).
3. **No LLVM and no third-party crates.** `std` only; declare libc functions by hand.
4. **The function is the unit of work.** Each one is checked and compiled alone,
   from its own text and the signatures it calls. So signatures are always written
   out, and code never contains absolute positions. The optimizer is the one
   exception: it may look at other functions' bodies to inline them, and it records
   every body it looked at so the cache knows what to redo.
5. **Errors are for programs to read.** Every one has a stable code, an exact byte
   range and, when one fix is clearly right, replacement text.

## Language

- Items: `fn name(a: T, mut b: T) -> T { .. }`, optionally `pub`, with attributes
  `#[test]`, `#[inline]`, `#[inline(never)]`, `#[inline(always)]` (inline ones have no
  effect). `fn main()` takes and returns nothing. At most 8 parameters.
- Types: `i8 u8 i16 u16 i32 u32 i64 u64 i128 u128 isize usize f32 f64 bool ()`, structs and fixed
  arrays `[T; N]` of these, nested as deep as wanted.
- Items also include `struct Name { [pub] field: T, .. }` with
  `#[derive(Clone, Copy, Debug, PartialEq)]` in any combination, `impl Name { .. }` with
  methods (`self`, `mut self`, `&self`, `&mut self`) and associated functions, `Self`, and
  `const NAME: T = <constant expression>;` for scalars.
- Struct literals (with shorthand `x`; no `..base`), field access and assignment, array
  literals `[a, b]` and `[v; N]`, indexing with a usize, `.len()`, `==` and `!=` on structs that derive
  PartialEq and on arrays, `.clone()`.
- `for i in a..b` and `for i in a..=b` over integers; `for x in array` when elements are Copy.
- `f32` and `f64`: arithmetic, comparisons, `as` to and from integers (saturating, NaN -> 0) and between
  `f32`/`f64`, literals like `1.0`, `1.5f32`, `1e-3`, `2.`, `1_000.5f64`, methods `sqrt abs floor ceil trunc
  round powf sin cos tan atan2 exp ln log2 log10 midpoint to_bits from_bits to/from_{le,be,ne}_bytes ..`,
  shortest printing (`{}` and `{:?}`, each with its own limits), `{:.N}`, `{:e}`/`{:E}`, `parse`, and the
  constants `MAX MIN INFINITY NEG_INFINITY NAN EPSILON MIN_POSITIVE`, `std::{f32,f64}::consts::*`. Integer
  types have `MAX`, `MIN`, `BITS`, `checked_*`, `wrapping_*`, `overflowing_*`, `saturating_*`, `isqrt`,
  `checked_isqrt`, `ilog`, `ilog2`, `ilog10`, `midpoint`, `to/from_{le,be,ne}_bytes`, and unsigned
  `carrying_add`, `borrowing_sub`, `carrying_mul`, `carrying_mul_add`. `i128`/`u128` lower to two 64-bit
  scalars in the front end (with `adds`/`adc`, `subs`/`sbc`, `MulHi`, and library helpers for division,
  formatting, and parsing). The sign and payload of a NaN are unspecified.
- Statements: `let [mut] x [: T] = e;`, shadowing, `=`, `+= -= *= /= %= &= |= ^= <<= >>=`,
  expression statements.
- Expressions: integer literals (decimal, hex, octal, binary, `_`, type suffix), `true`,
  `false`, names, calls, blocks, `if`/`else if`/`else` as values, `while`, `loop` with
  `break` and `break value`, `continue`, `return`, unary `-` `!`, all Rust binary integer
  and bool operators with Rust's precedence, short-circuit `&&` `||`, `as`, parentheses.
- Methods on integers: `wrapping_add`, `wrapping_sub`, `wrapping_mul`.
- Output is written at the end of every line, as Rust does, also into files and pipes.
- Macros: `println!` and `print!` with `{}`, `{name}`, `{{`, `}}`; `assert!(c)`,
  `assert_eq!(a, b)`, `assert_ne!(a, b)`, `panic!("literal")`.
- Literal types are inferred within a function as Rust does, defaulting to `i32`.
- `//` and nested `/* */` comments.
- `char`: literals and escapes, comparisons, `as u32` and other integers, `u8 as char`, the `is_ascii_*` methods,
  `to_ascii_uppercase`, `to_ascii_lowercase`, `is_whitespace`, `len_utf8`; `is_alphabetic`, `is_numeric`,
  `is_alphanumeric` only if their tables are small and exact.
- `Vec<T>`, `String`, `&'static str`, `&str`: see "Growing values".
- `println! print! eprintln! eprint! format! panic!` and the messages of `assert!`, `assert_eq!`, `assert_ne!` take `{}`,
  `{:?}`, `{name}` with width, fill, alignment, `0`, `+`, precision, `x X b o`, `#`; not width or precision from arguments.
  `{:?}` works for scalars, text, arrays, slices, vectors and structs that derive Debug, `{:#?}` need not.
  `assert_eq!` tells both values on stderr as rustc does (`left: ..`, `right: ..`).
- `std::process::exit(code)` and `std::process::abort()`.
- `enum`, `match`, `Option`, `Result`, `?`, tuples: see "Choices".
- Left out: modules in files of their own, `static mut`, `unsafe trait`, `f16`/`f128`, const generics of 128-bit
  integers, `LowerExp`/`UpperExp` as bounds or own impls, and the library beyond
  text, collections, iterators, numbers, formatting and `std::mem`. Unsupported syntax gets the code `unsupported` and names the feature.
- `rust_names.txt` lists what the library of Rust has. A name that is there but not in Pon gives `unsupported`, and never a similar
  name as its fix: `rchunks` is no misspelling of `chunks`. `unknown-..` is for what Rust does not have either.
- Checks Rust makes that Pon must make too: types, mutability, use of undeclared or
  uninitialised or moved names, borrow conflicts, private or missing fields, missing return values, `break` outside a loop, literals out of
  range. Constant expressions rustc denies by default (such as `255u32 / 0`) may be
  accepted and panic at run time.

## References

- `&T`, `&mut T`, `&[T]`, `&mut [T]`, `&str` may be the type of anything that has a type: a parameter, a variable, a result, a
  field, an element, a part of a tuple, and what another reference leads to. A struct or enum with references names their lifetimes
  (`struct Name<'a> { text: &'a str }`), and none that it does not use.
- `&place` and `&mut place` are expressions like any other. A method call borrows its receiver by itself, as in Rust. A
  reference may be passed on (Rust reborrows it), read and written through (`r.x`, `r[i]`, `*r`), and compared by value
  where Rust allows it. `&T` is Copy, `&mut T` moves. A variable `mut r: &T` may be made to refer to something else.
  `&[T; N]` turns into `&[T]` where that is wanted.
- **How long a borrow lasts** is decided as in rustc (NLL), within one function and never less strictly:
  - A value has a region for each lifetime in its type: one for each `&`, and the lifetime parameters of the structs in it, in the
    order in which the type is written. A region is the set of all the loans that anything in the function may put there. When a value
    of one type with regions becomes another, the sets of the first flow into those of the second, and back too where something could
    be written there (behind a `&mut`, or in a lifetime of a struct that is used behind one).
  - A loan is active wherever a variable with a region that has it may still be used later (liveness over the graph of `flow.rs`), and
    until the end of the statement or call for a value that is in no variable.
  - While a loan is active its place may only be read, or for `&mut` not be used at all; also not moved, overwritten, or
    left behind at the end of its scope. A temporary value ends with its statement, except where Rust extends it
    (`let r = &String::new();`).
  - Where rustc is subtler (two-phase borrows, loans that end by assignment), Pon may refuse, never accept, what rustc refuses.
- **Results.** A result with a reference borrows from the parameter Rust's elision rules name: `self` if it is a reference,
  otherwise the only parameter with a reference. Functions may also name lifetimes, `fn f<'a>(a: &'a str, b: &'a str) -> &'a str`,
  with bounds (`'a: 'b`). The caller sees only the signature, for which each call has regions of its own: what an argument has flows
  into those of its parameter, and what these have into those of the result. In the body, the lifetimes of the header are sets
  that may only have in them what the header says lasts long enough, or is `'static`.
- A parameter `r: &mut T` promises that nothing else refers to the place during the call.

- Besides `&place`, these borrow a part and may be written where `&place` may: `&v[a..b]` (also `a..`, `..b`, `..`,
  `..=b`) of a vector, array, slice or text, `s.as_str()`, `s.trim()`, `s.as_bytes()`, `v.as_slice()` and the like. They may also be
  the receiver of a method, an operand of a comparison, a `println!` argument, and the right side of `+` and `+=` on a String.
- `&String` turns into `&str`, and `&Vec<T>` and `&[T; N]` into `&[T]`, where that is wanted.
- `&'static str` is a Copy type that may be used anywhere, also in fields and elements, also written `&str` in the type of
  a constant and of a `let` whose value is static. Text literals have this type.
- `for` holds a borrow for the whole loop: `for x in &v`, `for x in &mut v`, `v.iter()`, `v.iter_mut()`,
  `for (i, x) in v.iter().enumerate()`, `for c in s.chars()`, `for (i, c) in s.char_indices()`,
  `for b in s.bytes()`, `for w in s.split(..)`, `split_whitespace()`, `lines()`. There `x` is a reference with the type rustc gives it, and is used
  like a reference parameter. In the body the borrowed variable may only be read, or with `&mut` not be used at
  all. (rustc allows more when the loop ends right after; Pon refuses.) `for x in v` takes the vector.
  Ranges take `.rev()` and `.step_by(n)`.

## Choices

- `enum Name { A, B(T, U), C { x: T } }` with the derives and `impl` that structs may have; `Name::A`, `Self::A`. An enum without values
  in it may give numbers (`A = 3`) and be turned into an integer with `as`. Tuples `(A, B)` with `.0`, `()` for none. `Eq` may be derived.
- `Option<T>`, `Result<T, E>` for every `T` and `E`, with `Some`, `None`, `Ok`, `Err`.
- Patterns: `_`, names (`mut x`, `ref x`, `ref mut x`, `x @ p`), literals and ranges of integers, chars and bools, text literals, constants,
  tuples, structs and variants with `..`, `&p`, `p | q`, nested. A pattern without `&` for a value behind a reference
  binds references to its parts, as in Rust.
- `match` with guards, `if let`, `while let`, `let .. else`, `let` and parameters and `for` with patterns that always fit, `if let .. && ..` chains,
  `matches!`. A `match` must cover every value; the error names what is missing (`non-exhaustive`). An arm that is
  never reached is fine, as in Rust.
- `?` in a function that returns `Option`, or `Result` with the same error type. `fn main() -> Result<(), E>`: on `Err` it prints
  `Error: {:?}` to stderr and the exit code is 1.
- `Option`: `is_some is_none unwrap expect unwrap_or unwrap_or_default take replace insert as_ref as_mut as_deref copied cloned ok_or or and xor`.
  `Result`: `is_ok is_err unwrap expect unwrap_err expect_err unwrap_or unwrap_or_default ok err as_ref as_mut`. Both: `==`, `{:?}`, `clone`.
  Those that take a closure come with closures.
- What returns them: `pop first last first_mut last_mut binary_search get get_mut` (the last two with an index or a range);
  text `find rfind split_once rsplit_once strip_prefix strip_suffix get`, `chars().next()`, `chars().last()`, `chars().nth(n)`, `parse::<T>()` for integers, `f64`,
  `bool`, `char`; integers `checked_add` and the like, `overflowing_`, `saturating_`, `pow`, `abs`, `min`, `max`, `rem_euclid`; `char::from_digit`, `to_digit`,
  `char::from_u32`. The errors `ParseIntError`, `ParseFloatError`, `ParseBoolError` print as Rust's do.
- **Layout** (`layout.rs`, `lower/tag.rs`): as compact as rustc's, whose algorithm it follows. `tests/layout.rs` compares sizes and
  alignments of random types with rustc's. A *niche* is a run of numbers that a scalar in a type never is: 2 and up for a bool, 0x110000 and
  up for a char, the unused numbers of an enum's tag, for addresses 64 numbers near the highest. If all variants but
  the largest have room beside its best niche, numbers of that niche stand for them. Otherwise there is a tag, U8 or larger.
  What is left of a niche serves the types around it.
  - Zero is in no niche, because a value that was moved away has a zero in its capacity, address or mark (see "Values in memory"). `Some` of
    something moved is therefore still `Some`. An address may be 0 too (an empty vector) or small (elements without size), so `None` of a
    reference is not null as in rustc. Nobody can observe that.
  - `Cell`, `RefCell` and the atomics offer no niche. The library's own structs keep the order of their fields, since its code
    relies on it. What begins with an address (`Vec`, `String`, slices, text, `Box`) has its niche there. No length has one:
    a list of elements without size may be `usize::MAX` long. Such elements are all at one address (`special::STEP` is 0), so that none
    of their addresses is the number of a niche.
  - Everything else asks `lower/tag.rs`: `is_way`, `second`, `branch_ways`, `way_at` read which variant it is, `put_way`, `set_way`,
    `put_second`, `forget_way` write it. No other code knows where that is.
  - Parts of different variants share scalars if they begin at the same byte and are made of the same ones. If other scalars overlap,
    the type is `mixed`: in memory it is copied by its bytes, and in locals each scalar has its own. When such locals go to memory, all are
    written and then those of the actual variant again, without a branch (`uncover`). A bool that something else lies over is a U8 in locals.
    `pon_opt` keeps loads and stores of a Usize apart from all others; `IrFn::mixes` says for which types it must not do that in a function,
    because they lie over an address or length in some enum there. A part may write over the number of a niche in it, so that is
    written again after the parts. Scalars that a variant does not have may be copied, not used.
  - A `Cast` from Usize to Usize changes nothing and tells `pon_opt` that the number is an address, less than 2^63, so
    that a comparison with a niche just after `Some(&x)` goes away (`walk::marked`). It is written where such a `Some` is made.
    `clean::unmark` removes it before `select`. The interpreters of `pon_ssa` stop if it is not true.
  - `compound_shape` makes the shape of a tuple, `Option` or `Result` once for each type (`Types::shapes`), as `Struct::shape` does. Of a
    type with something open in it, `Shape::inner` keeps the shapes of the parts, so that each is made once for each question.
    `Option`s are the most frequent, and `shape_of_option` finds theirs directly. Whether a type is too big is mostly clear from
    an upper limit (`at_most`, `Struct::most`), for which no shape is made.
  - In `pon_opt`, `promote` lets variants with a length and a smaller number at one place live in one register (`Words`).
- A `match` becomes branches on that number, and tests nothing twice.

## Growing values

- `Vec<T>` for every `T` that may be a field, also itself. `Vec::new`, `with_capacity`, `from([..])`, `vec![a, b]`, `vec![v; n]`,
  `push`, `len`, `is_empty`, `clear`, `truncate`, `resize`, `insert`, `remove`, `swap_remove`, `append`, `extend_from_slice`, `clone`,
  indexing, `==`. Slices, arrays and vectors: `swap`, `reverse`, `sort`, `sort_unstable`, `contains`, `fill`,
  `copy_from_slice`, `to_vec`, `len`, `is_empty`, `starts_with`, `ends_with`, `concat` and `join` for text.
- `String`: `new`, `from`, `with_capacity`, `to_string` (on text and scalars), `to_owned`, `push`, `push_str`, `insert`, `insert_str`, `+`, `+=`, `len`,
  `is_empty`, `clear`, `truncate`, `clone`, comparisons with text, `contains`, `starts_with`, `ends_with` (text or char),
  `trim` and its `_start` and `_end` forms, `repeat`, `replace`, `to_uppercase` and `to_lowercase` only as their `to_ascii_` forms. Cutting inside a character panics as in Rust.
- `capacity` of `Vec`, `VecDeque` and `BinaryHeap` gives the number that Rust gives: lists grow, shrink and are collected
  with the same room, also where Rust collects in place (`pon_source`). Text and maps get other room than in Rust, so `capacity`
  of a `String`, a `HashMap` or a `HashSet` is refused, and that of a list of single bytes,
  which may come from one, or of elements that are larger in Pon than in Rust (`exact`), when the copy for that type is made (`sure_room`). A program is refused, too,
  if it asks for the capacity of any list and also collects in place what comes from elements of which nobody here knows how large they are in Rust, such as closures (`together`).
  `clone` of a value that nobody else has hands it over as it is only if it has no such list. Addresses and anything else that shows how memory is managed are refused.
- A vector or String is three Usize: address, capacity, length. An empty one owns nothing. Growing doubles
  the capacity, so `push` is constant on average.
- Values are freed when Rust would drop them: at the end of the scope or statement, when overwritten, when an owner is
  dropped; with a flag where a move happens on some paths only. A panic or `exit` frees nothing.
  Every program that ends normally must have freed everything.
- **Constants.** What a constant expression shows by itself (numbers, tables, other constants) is found by looking at its syntax tree
  (`consts.rs`). All else is run: the expression is checked and lowered like the body of a function, and `run.rs` interprets the IR, with the
  same limits as rustc (128 calls deep, 2,000,000 turns), so there is one meaning of the code and not two. Any number of
  constants may lead to each other, in whatever order they stand; rustc stops at 128 of them where each stands before the one it needs. `fixed.rs` says what a `const fn`
  may do, which rustc has a list of too. A constant in a trait, or in an `impl` with type parameters, is a function without parameters to
  everything that looks for implementations, defaults and bounds; its value is found for each choice of types when a copy of a generic
  function needs it, and an `assert!` that fails there is an error of compilation. A `static` is read through a `&` that points to its table,
  which gives it all the rules of a place that nobody may change. Each function has a table of its own, so a program with a `static` may not
  compare addresses.
- **`impl Drop`.** The order can be seen, so it is that of rustc: variables backwards, parts forwards, temporaries at the end of
  their statement. Whether a value is still there, most types say themselves: a String without memory, a variant without values,
  a Box or a type of the library whose first word is 0. A type with a `drop` in the program has no room for that and is laid as
  in Rust, so a flag beside the variable is set when it moves away (`lower/flag.rs`). If only a part of such a value moves away,
  the function is lowered once more with a flag for each part, also for parts in a `Box`. Flags that are never set, and their
  tests, are not in the code. `Types::is_loud` says whether the `drop` of a program can be seen in a type (`dyn` always counts);
  where it cannot, parts are still freed in the order that is cheapest. `tests/drops.rs` compares random programs with rustc.
- **Items in functions** are items like others. `scan` notes on its fast way through a body what may begin one: a keyword that comes
  first in a line or after `{`, `}` or `;`. The parser skips an item only where `scan::begins_item` says the same, so none goes unseen.
  `Item::within` is the block around it; after lowering, `Item::unknown_to` refuses whoever uses it from elsewhere, or by a path. An
  `impl` block without functions gets one that nobody can call, since bounds are checked with functions.
- **Modules** (`modules.rs`) are gone after the file is read. Every item gets its whole name, `shapes›Circle::area`, with a character that no
  program can write; what stands at the root keeps its plain name. A file with a `mod` is read twice: first for all names and `use`s,
  from which `Draft::build` makes a table of what each short name means in each module and from where it is seen, then with
  the table, so that every type in a declaration is whole at once. Bodies look their names up in the same table.
  Its key is module, name and **space**: Rust keeps the names of types (also modules, traits, aliases) apart from those of values (functions,
  constants, what makes a `struct S(..)` or `struct S;`), and whoever looks something up says which one is meant. The constructor of a struct
  is seen only where all its fields are, so whoever imports the struct from elsewhere gets the type alone.
  A **block** with items or a `use` in it is a module without a name in this table, as in rustc: what is not found there is looked up in what
  stands around it, up to the module. The parser finds the blocks of a function by how far behind its beginning they begin
  (`Modules::blocks_in`), so nothing in a body depends on the order of its `use`s and items. A name
  that means nothing becomes one that nothing has (`?private›x`), so no other code needs to know of modules, and `explain` makes the message
  from it. A file without `mod` has no table and is read once, unless one
  name is that of a type and of something else (`Scanner::splits`), or a function has both a `use` and items: then it gets one too.
  Explicit `use`s settle before `*`, which they hide. A name for which two `*` bring different things is `vague`: nobody can write it, and
  `unclear` lists what may be behind it, because rustc still lets methods of one such trait be called, with a warning, and
  which one depends on its order of work; Pon says `ambiguous` there.
  What a `use` *begins* with is checked more strictly, as in rustc: something that a `*` brought, or that has a `#[derive(..)]` (for rustc it
  comes out of a macro), must not hide another thing of that name further out, in the same `*` or in what is known everywhere (`E0659`).
  `P::{self}` and `P::{}` look only at types, and only at what can hold names (`Import::itself`).
  `Draft::build` goes over all `use`s until nothing changes, but looks one up again only after a change that it can see (`told`, `moved`),
  and once for all blocks of a module that have the same `use` (`shared`): agents write `use` into functions, so that has to cost nothing.
  `names::INDEX`, which finds a name of the library, is made when the compiler is built.
- **The table after an edit** is an item, `#modules`, but nobody depends on it as a whole. `Modules::renamed` compares the old one and the new
  one by path and says which names mean something else in any module (`names`), what they mean on either side (`means`) and which items now
  stand elsewhere (`moved`). A body is redone if it has such a name in its text, or, if a trait is among `means`, the name of one of its
  functions; that is enough, since a path is looked up word by word. A block is known by its function and its number there. Declarations with code in them (array lengths, constants) count as
  changed then, and so do those with a name that the compiler knows too, if an item of that name comes or goes (`hides_built_in`): they look the same.
  From there on `reached` goes as for any other change. A new private function in one of 100 modules redoes one function.
- **Labels** are gone after parsing: a `break` or `continue` says how many loops outwards it goes, and a block with a label is a
  loop that never comes back.
- Work that is too long to repeat at every use is done by functions: a struct that needs it
  brings its own to drop, clone, compare and print itself, as code of its declaration; what is common to all programs (growing,
  comparing and searching text, padding, ..) is a small library, compiled once per process, of which a program contains
  only what it uses.
- Running out of memory ends the program with an error; a length beyond `isize::MAX` bytes panics.

## Moves

Types without `Copy` move, as in Rust: a use after a move is an error, on every path and
around loops, and moving a part of a value leaves the other parts usable. Moving out of a reference, or of an array element, is an
error. Arrays are Copy when their elements are.

## Values in memory

- Struct layout: fields at their natural alignment in the order that rustc chooses, large alignments first and a niche near an edge; size
  rounded up to the largest alignment. The scalars of a struct are numbered as they are declared, not as they lie. Nobody can observe it. Bool is one byte.
- A variable whose address nobody takes is split into one IR local per scalar, so the
  backends see only scalars. Otherwise it lives in a slot (`IrFn::slots`). Arrays indexed
  by a variable always live in slots.
- Passing: a scalar is one argument; `&T` is an address; `&[T]` is an address and a
  length. A struct or array of up to 4 scalars is passed as those scalars, a larger one as
  the address of a copy that belongs to the callee. A result of one scalar is returned; a
  larger one is written to an address passed as a hidden first argument.
- The backends allow 8 arguments that are not F64 and 8 that are. If the scalars of all parameters, the hidden
  result address included, do not fit, structs, arrays, String and Vec parameters are passed by the address
  of a copy that belongs to the callee, the one with the most scalars first (the leftmost of equals), until the rest fits. A
  signature that still does not fit is refused with the code `unsupported`.

## Declarations

A type or constant is declared like a function: it has a name and a `SymId`, and the driver compares its
declaration with the one before. A function depends on every declaration it mentions, directly or through
others, so editing a struct redoes exactly the functions that use it.

In a program where thousands of types refer to each other, one leads to all of them. So a function completes a type that
stands only behind a vector, box or reference when it does something with a value of it (`Types::touch`), and what holds for all
types that one leads to is found out once per file (`Sigs::leads_to`, `Flow::facts`). If a type is asked about that was not completed,
the function is done again with all of them completed (`as_needed`): slow, but never wrong. An edit finds the functions
through `leading`.

## Stage 4d: generics, traits, closures and the library in Pon

This is the plan of the stage. What it replaces above is changed there when it is done.

**One copy for each set of types.** A function with type parameters is checked once, against its bounds, as in rustc,
and lowered for each set of types it is used with. So the unit of work and of the cache is a pair (function, types), called an
*instance*. A function without type parameters is the instance with no types, and nothing about it changes.

- `Generics` of a declaration: the lifetimes, the type parameters (those of the `impl` first; in a trait `Self` is number 0),
  the bounds from `<..>`, `where` and `impl Trait` in a parameter (which is one more, unnamed, type parameter), and which lifetimes outlive which.
  They are part of the signature, and with them, for functions that need instances, the text of the body, since who makes an instance needs it.
- `Sigs::instance(function, types)` gives an instance a `SymId`, under a lock, because functions are lowered in parallel. The numbers
  depend on the order in which that happens, so nothing visible may; the driver orders instances by who calls them.
  A type in the key is written out with everything needed to lay it out. A closure is written as the instance it stands in, its number there,
  and the types of what it captures, so a function that is given a closure depends on no body.
- `provide` makes instances like the helpers of a struct: from the key and the declarations alone. Its `uses` lists the function it is an instance of,
  the declarations of the types, and every trait whose implementations were looked through (adding an `impl` counts as a change of its trait).
- Lowering a function also lowers its closures; `Lowered::inner` has them.

**Types.** A `Tv` may also be: a declared type with arguments, a type parameter, a projection `<T as Trait>::Name` of a parameter that nothing more is
known about, a closure of this function, or a function by name. Every instance first maps the types its body mentions to
*concrete* ones, in which a declared type with arguments has its own entry in `Types::structs`, equal types are one number and nothing is open.
From there on lowering knows nothing of generics.

**Traits.** `traits.rs` answers `T: Trait<..>` from the bounds in scope and from the implementations, those of the file and of the library, by unification. As in rustc:
bounds win over implementations; a question whose type is still open waits, and is asked again whenever the checker needs to know a type; if only one implementation fits, what it says is taken over;
`<T as Trait>::Name` becomes a variable until the question is answered. A call of a trait's method names the trait's function and the types;
which implementation that is, is looked up again when an instance is lowered, with concrete types, where there is always exactly one answer.
Two implementations that overlap are refused, as is one for a type of the library of a trait of the library.

**Methods** are found as in rustc: for the type of the receiver, then for what it leads to, each by value, by `&` and by `&mut`; what a type has itself before what traits give it.
The methods in `builtin.rs` count as the type's own. The rest is ordinary code in `std.pon`.

**Closures** are anonymous types with one body each, and calls of them are direct. What a closure captures are places (`self.x`, not `self`), by the strongest use
in its body: by reference, by `&mut`, or by value, and with `move` always by value. The kind (`Fn`, `FnMut`, `FnOnce`) follows from that, and the types of its parameters from the bound
on the parameter that it is given to. A closure's value is a struct of its captures. For the borrow checker making one is borrowing or moving them, and using it is using them. Its body is checked in its own graph.
A function's name, or that of a variant, is a value of a type without size that can be called in the same way.

**References anywhere.** Each type has as many *slots* as there are lifetimes in it: one for each reference, for each lifetime argument, and for each type parameter as long as it has no type. A variable has a region (a set of loans)
for each slot. Where a value goes from one place to another, each slot's loans go along, and back as well where the type allows no other lifetime there (behind `&mut`, and in arguments that a
declaration puts in such a place). A call connects the slots of its arguments and its result as the lifetimes in the signature say. So `Vec<&T>`,
`&mut Vec<&T>`, `struct Parser<'a> { tokens: &'a [Token] }` and iterators are one case. The lifetimes of the function's own signature are regions that outlive its body, and what flows from one into another must be declared.

Each slot has a way (`Way`): a lifetime may get shorter (`Along`), it may get longer where a function is given something (`Against`), or it stays
the same (`Both`: behind `&mut`, in `Cell`, in the arguments of a `dyn`, in what `impl Trait` hides, and in projections). Everything that compares two types with
lifetimes goes through `relate` with these ways, through `agrees` for what can be called, or through `equate`, which is for the arguments of traits.
A type that is written in a body (`let`, `f::<&'static str>`, `Self::new`, an alias, a pattern, `as`) is noted in `Checked::says` and holds for the node that it stands at.
It must be well formed: `&'a &'b T` needs `'b: 'a`. The header of an `impl` is checked in the same way (`flow::fits`). An expression whose value can have
lifetimes must never give `NO` for its regions, or what it borrows is forgotten.

A type that cannot be resolved again in lowering is an internal error with a message (`Sigs::lose`), and never `()`.

**The library.** `std.pon`, `collections.pon`, `process.pon`, `io.pon`, `extras.pon` and `shared.pon`
hold traits, iterators, the methods of `Option`, `Result`, slices and text that take closures, maps,
sets, the heap, the deque, `std::env`, `std::io`, `Rc` and `RefCell`, in ordinary generic Pon, plus
the operations on memory that `library.pon` also uses. Its names are found after those of the file;
those outside of Rust's prelude need their `use`, or their path. What a `Cell` or `RefCell` holds lies in it,
as in Rust, and changes behind `&`; so a function promises the optimizer nothing about a `&T` with one in it (`Types::holds_cell`). `BTreeMap` is a B-tree, which halves the keys of a node to find one; Rust goes through them, so a `cmp` that prints or counts shows a difference (Rust promises nothing about it). `HashMap`
keeps its entries in the order of insertion and an index beside them; the order Rust gives is not
specified, and this one is the same on every run.

**Prepared library.** When `pon` is built, `crates/pon/build.rs` runs
`pon_front::pre::generate_checked` over all `.pon` library files (`std`, `collections`, `process`,
`io`, `extras`, `shared`, `library`, `sort`) and embeds the resulting `pre_lib.bin` in the binary.
Any scan, type, check or encoding fault in a `.pon` file stops `cargo build` with the diagnostic and
its place in that `.pon` file. At run time `PreLib` borrows its symbol, hash, impl, method and
`written_traits` tables directly from those bytes (zero-copy) and decodes each `Sig`, pre-checked
`Plan` and `library.pon`/`sort.pon` `IrFn` lazily on first use, trusting the pre-checked plans
instead of re-checking library bodies. Writer and reader share one set of macro definitions in
`crates/pon_front/src/pre.rs`. Trust rests on `build.rs` checking every body at compile time plus
tests: `library_is_right` and `all_of_it_compiles` check every library body live from source,
`codec_writer_and_reader_match_all_variants` round-trips every encoded form, and
`prepared_library_equals_live_source` compares prepared tables, plans, IR and diagnostics against
source. Someone editing a `.pon` library file does nothing extra (`cargo build` regenerates
`pre_lib.bin` automatically); someone adding a field or variant to `Sig`, `Type`, `Plan` or `IrFn`
updates the corresponding macro entry in `pre.rs` (exhaustive matching makes omissions a compile
error).

**What stays fast.** `for` over ranges, elements and text is lowered as before when nothing else is done to the items. In release builds the inliner has to turn the rest into the same loops, for which `next` is small
and has its state in one struct.

**`dyn Trait`** stands behind `&`, `&mut` or `Box` and is two words: the address of the value and that of a table with the
function that drops it (or 0) and those of the trait, one table for each pair of type and trait. A lifetime that is not written after `dyn` is
filled in as in rustc. Calls through the table and through function pointers are the same instruction, `CallAt`; `FnAddr` gives an address.

**An `impl` of a library trait has only what the library uses.** Operators and iterators of Pon do not always call the functions that
such a trait has with a body (`ne`, `lt`, `max`, `nth`, `count`), so an `impl` that writes them is refused and not ignored.

## Pipeline

`scan` (whole file) -> `lower_fn` per function -> `compile_fn` per function ->
`pon_link` (whole program). `crates/pon_ir/src/lib.rs` is the exact contract.

| Crate | Job |
|---|---|
| `pon_ir` | Shared data types only |
| `pon_front` | Lexing, parsing, checking, lowering |
| `pon_codegen` | IR to ARM64 and x86-64 |
| `pon_link` | Mach-O files with their signatures, ELF files, running from memory |
| `pon` | Command line, background process, incremental cache |
| `pon_fuzz` | Random programs compared against rustc; speed tests |
| `pon_ssa` | The optimizer's representation, a verifier, and interpreters that define what both representations mean |
| `pon_opt` | `IrFn` to optimized SSA, including inlining |
| `pon_emit` | Optimized SSA to ARM64 and x86-64 with selection and register allocation |

## Command line

`pon check|build|run|test FILE.pon [-o OUT] [--json] [--time] [--no-daemon]`, `pon stop`.
Exit codes: 0 success, 1 compile errors or failed tests, 2 bad usage or internal error;
`run` returns the program's own code.

## Incremental builds

A background process per user keeps, per file: item texts, signatures, callees and
compiled code. After an edit it scans the file, redoes functions whose text or callee
signatures changed, lays the program out again and runs it from memory. `--no-daemon`
does the same work from nothing and must give identical results.
The main file is read each time. Its name must still lead to the same file, of the same size and with the same
times as before the read. If that changed, the command reopens the file after a short pause, up to three times.
Only the text that was read goes into the engine. On Unix a change during the background read sends the work
back to the caller, who has the rights to reopen the file.
An instance made for a closure does not depend on the text around it (its key says which function the closure stands
in, and its number there), so it is kept through edits of that function as long as that number and the types it captures stay. The closure's own
code is made again with the function, and release code that contains it is redone if it came out different.
Every program has the names of its functions in its symbol table (`label`), so `sample PID`, `nm` and `otool -tv` show them.
What is redone and gives the same IR keeps its code and version, so nothing that contains it is redone either.
A function whose result has an `impl Trait` counts as changed whenever it is redone, since its users know what is hidden.
A new method `Type::name` redoes only the functions with `name` in them that met `Type` the last time, written or not
(`uses`), or have its name in the text; `Sigs::owner_of` says why that is enough.
If the header of an `impl` or a trait reaches a changed `use`, alias or constant by name, it counts as changed itself (`reached`), on
the side before the edit and on that after it. Everything is redone if the first `mod`
of a file appears or the last one goes, and for a few kinds of `impl` (`affected_by`).
What a removed or changed item affects is asked for with the signatures from before the edit.
`#[cfg(test)]` traits and `impl` blocks count only in tests for `check`, `run` and `build` (`Sigs::sees_tests`), but for all code in `rustc --test`.
So `test` checks a file that has some a second time, in an engine of its own (`Engine::for_tests`) that sees them everywhere, and runs its code.
That engine is brought up to date and reuses its code like the first, and remembers which tests passed.
Quick code of library functions is made only for debug builds that run or are written, not by `check` or `--release`.
While lowering, lists take the memory of earlier ones on the same thread (`list.rs`); they are always emptied first.
The background process also keeps one process ready that has nothing to do yet: it gets the next
program and starts it, which saves half of the time that starting a process takes.
`test` does not rerun a test that passed if all that decides about it is as it was then (`Passed` in `engine.rs`): the functions
that it can reach, its attributes, the limits of the system, and a time limit that is not shorter. One that can reach something outside of the program always runs.
No test starts before the command knows that tests start, so none runs twice when the background process ends (`proto::TESTING`).
Each test has a clock of its own that ends it (`sys::limit_children`), so the time limit is the same while the background process is busy.

## Optimizer

Two tiers. The first (`pon_codegen`) makes every edit instant. The second
(`pon_opt` then `pon_emit`) makes code fast, for release builds and for busy
functions. There are no more tiers, and no speculation: Pon is statically typed.

**Goal:** within 20% of `clang -O2` on integer code in `--release`. If the passes
below are done and it is still further away, LLVM may be offered as an option for
final release builds only.

**Measured 2026-12-28 (M4), in processor cycles:** 0.90x of `clang -O2` on the twenty-seven programs
of `pon_fuzz bench`, so LLVM stays out. That average is helped by `order`, where C calls the slow
`qsort`; without it Pon takes 0.94x. Furthest behind are `report` (1.5x), `keywords` and `rows`
(1.3x), then `scanner`, `addrows`, `words` and `nbody` (1.1 to 1.2x).

`rustc -O` takes 1.05x on the same programs.

Build times for 3,000 functions, whole process: full build 6.9 ms, release build 12.9 ms (`clang -O0` 424 ms and
`-O2` 1,680 ms, rustc 890 ms and `-O` 6,840 ms; 2,450 ms for exactly the text that Pon gets, whose `main` starts
from a constant, while the Rust and C files start from the number of arguments); from an edit to the result about 3.1 ms.

- **Representation:** SSA over a control-flow graph with block parameters, in flat
  arrays (`pon_ssa`). No e-graphs and no Sea of Nodes: Cranelift's author measured
  about 0.1% from multi-value e-graphs, and V8 halved compile time by leaving Sea of Nodes.
- **Which functions:** those that `main` still calls once small ones stand in their callers, found while optimizing
  (`Engine::optimize`). `Use` is the one answer to how a function is called: from one place only, how deep in loops (`heat`,
  those of its callers included), and whether it can come back to itself. The engine works it out for the whole program, never
  from what is optimized already. The inliner is generous where a call runs often or the callee's own code goes away, and careful
  elsewhere, because the growth of cold code costs compile time and gains nothing. Functions that call themselves have a small
  limit for their frame, which every turn pays for, but not the lowest one for code: two of a circle in one frame save stack.
  `Use` is part of what release code is kept by, so an edit optimizes again only what looks different from there.
- **What callers need to know** (`known.rs`): which of those it is given may be stored or returned decides what stays in
  registers around it. The engine has one answer per function for the whole program. Each body is read once for what it does
  itself; the rest are equations between the functions that pass addresses on, with the smallest solution. So neither the
  order of the threads nor who asks first matters, also for functions that call each other. Release code is kept by the
  answers it was made with, not by the bodies behind them. The size of a function is kept the same way: it counts with the small
  ones that will be inlined into it. In a circle of functions each is counted from itself on, until a call leads back.
- **Passes, in order:** inline small functions bottom-up; build SSA with folding; one
  walk in dominator order for value numbering, simplification, facts from branches
  and value ranges (which remove overflow checks); dead code and control-flow cleanup
  with loop rotation; hoisting out of loops, limited by register pressure; division by
  constants; conversion of small branches to selects.
- **`settle`:** a value put together in a slot and then copied is put together where it goes
  right away, the place for a function's result (`Promise::out`) included, if no byte of the two is in
  use at the same time. Writes to a slot that nothing reads later go away too. It runs after the first simplification, which finds
  out what was moved and needs no drop. Its work is limited, so that huge functions stay fast to compile.
  In a loop such as `r = r.mul(&b)` two places take turns: the call reads one and writes the other, so nothing is copied. For that each write to one of
  the two is looked at: what was written to the other before must not be read later. A copy made number by number, as those of small structs are,
  counts as one if a call was given the slot. `walk` lets a call read the original instead of a copy of it, unless it gets the original too and
  could compare the addresses. If the call panics, the place is half written, which nobody can see: after a panic nothing of the function runs.
- **`bytes`**: a number put together from bytes in memory, or taken apart into them (`from_le_bytes`, or by hand), is one wide load or
  store. Loops of a few turns that write into a slot are unrolled for it, as those that read are.
- **`among`**: a condition made of several tests of one number (`matches!(c, 'a'..='z' | 'A'..='Z' | '_')`) gets fewer of them: one range
  for neighbours, one test for two sets that differ in one bit, and on x86-64 a look into a word of 64 bits for many that are close together.
  There also `r < 8 && c < 8` becomes a test of `r | c`; ARM64 has an instruction that compares and joins (`ccmp`), so each keeps its own.
- **`soon`**: two values that only one operation needs are combined as soon as both are there, which frees a register.
- **`group`** runs last, with `--release` only: simple loops over arrays work on 16 or 32 bytes at a time
  (`Op::Packet`), sums of `u32` into 64 bits on 128 bytes, counting bytes
  (all comparisons) on 64, and sums of decimals are unrolled in their order, so that every bit stays the same.
  Where the library is quicker with a plain loop in release than with the words of a debug build, `in_release` gives the function that stands
  for it (`count_chars_long`); such a long loop is there once (`stays_alone`), and the part for short texts goes into the caller.
- **`pairs`**, after `group` and with `--release` only: the same operation on neighbouring decimals (the `x`, `y` and `z` of a struct, the
  rows of a matrix, a complex number) is done on two or four at once (`Ty::F64x2`, `F32x4`, `F32x2`). It begins at stores to neighbouring
  places and at the terms of a sum, and keeps a tree of operations only if it saves clearly more than
  the moves between lanes cost (`Op::Join`, `Op::Half`). Numbers that were written one by one just before are not read together: the
  processor would have to wait for the stores.
- **`sums`**, just before it: numbers that a loop works on in the same way from turn to turn, such as `fx += dx * f; fy += dy * f; fz += dz * f;`, are
  lanes of one vector for as long as the loop runs, over branches and `continue` too. That saves registers above all: ten running sums leave
  none on x86-64 for the rest of the loop. Nothing else in the loop may look at such a number. Before the loop and behind it the lanes are
  put together and taken apart on ways that are not part of any loop. Behind the loop a vector may be in use across a call: on ARM64 only 8 bytes of a register
  survive one, so the allocator gives such a vector a place on the stack.
- **Back end:** instruction selection, then a register allocator with live-range
  eviction and copy hints. Allocation quality is the largest single gain.
- **Left out until measurements ask for them:** vectorization beyond `group`, `pairs` and `sums`, general unrolling,
  instruction scheduling, profile guidance.
- **Tried and not kept:** fewer range tests for a number whose ends are known (`among`): chess needed 0.3 % fewer instructions, nothing else changed.
  0 instead of an argument that no way reads with the variant that is known, and one parameter for two that always get the same: a sum over an enum
  of numbers and decimals needed 7 % fewer instructions but the same time, and `scanner` took 7 % longer on two AMD processors.
- **Jump tables:** a `match` of many numbers is a tree of comparisons for every pass before the last one. The code generators
  replace a tree that does nothing but compare one number by one comparison and one jump through a table behind the code:
  `pon_codegen/src/table.rs` finds it in `IrFn`, for debug, and `pon_emit/src/table.rs` once registers are known. LLVM does so
  from 4 cases on. We measured from how many parts on it is faster (a Neoverse N2 was 28 % slower with 10 parts in release): 12 on
  ARM64 and 8 on x86-64 in debug, 16 and 12 in release.
- **Tables of constants:** a `match` that only chooses between constants, with 4 cases or more, becomes a load from a table
  (`pon_opt/src/lookup.rs`), before small branches become selects. A number outside of the table gets its last place, so nothing
  is left to guess. If other numbers lead elsewhere, those between the cases have a value there that no case has.
- **Heap:** the parts of a vector stay in registers through loops where aliasing rules allow it (`Promise` in
  `pon_ir`); the first turn of a loop may be split off so that checks and loads can leave it (`peel`).
- **Memory:** slots whose address does not escape become scalars, after inlining (`promote`),
  also where variants of an enum have whole numbers of different types at the same bytes (then those are one word; of a decimal, its bits: `Op::Bits`),
  and a place that a loop reads and writes is kept in a register (`carry`). Loads are
  shared and stores forwarded within what `Op::writes` allows.
- **Known branches:** a way into a block that already knows its branch goes around it (`thread`); in `while let Some(p) = at { .. at = next(p) }`
  each turn goes straight to the next or out, if all ways back know which.
- **Late reads:** what is needed on one side of a branch only is read there (`clean::late`), if nothing writes in between; what is the same in
  all turns of a loop stays where it is, for `hoist`.
- **Decimals:** never reassociated, fused or approximated: results are bit for bit those of rustc.
- **Effects:** a check is deleted only when a range or an identical dominating check
  proves it safe. Printing, calls and panics keep their order.
- **Testing:** `pon_ssa::verify` after every pass, `pon_ssa::interp` before against
  after, `pon_fuzz` against rustc, a checker for register assignments, and a switch
  per pass.
- **Cost limit:** nothing may be worse than near-linear in function size. Oversized
  functions fall back to the first tier.

**Using it.** Optimized code is cached by function across runs, which should help more
than replacing code inside a running program, because most runs are short. Replacing it
in a running program comes later, by swapping entries of a table that calls go through.

## Atomic operations
Both generators consume `Atomic { op: AtomicOp, ty: Ty, args }` (`Inst` has a vector, SSA `Op` a pool range).
The operands are a naturally aligned Usize address, then zero (Load), one (Store, Swap, Add, Sub,
And, Nand, Or, Xor, Max, Min) or two (CompareExchange: expected, desired) integers of type `ty`.
The last operand is the order as U8 (Relaxed 0, Acquire 1, Release 2, AcqRel 3, SeqCst 4).
CompareExchange has one more U8 for failure. It is strong, which also implements weak.
Fence and CompilerFence take only the order and have Unit type. Stores and fences return Unit,
everything else the old value. Arithmetic wraps. Min and Max use the signedness of `ty`.
All are effects and memory barriers to the optimizer. A target can strengthen a dynamic order to SeqCst.
CompilerFence alone needs no machine instruction. AtomicBool uses Ty::U8, one byte containing 0 or 1.
Results use the ordinary register convention: u8, u16 and u32 are zero extended and i8 and i16 are
sign extended to 32 bits. On ARM64, Platform::has_lse() permits the single-instruction read-modify-write
forms. Baseline Linux ARM64 uses load-exclusive/store-exclusive retry loops. NAND needs a loop on both.

## Threaded programs (design)

The linker chooses one allocator for the whole image from the reachable routines, including indirect
callees. If thread creation is reachable, every allocation, reallocation and free uses the system heap.
Release heap entry points wrap the system calls to preserve the register contract of optimized callers.
No thread may return a block to a different heap. Without threads, keep the existing release allocator
and its entry points byte for byte. Debug already uses system allocation. A change of reachability must
invalidate the linked image. A daemon with multiple threads may only fork to exec.
Start a standby process while the daemon is single-threaded, or use posix_spawn for a fresh runner.
Before enabling threads, use strerror_r with caller-owned storage. StdinLock and StdoutLock take the
corresponding FILE lock for their lifetime, including direct buffer access. Serialize each complete
panic report under the stderr lock.

### Panic cleanup

Choose cleanup after macro expansion, before lowering. Without an observable destructor
a panic exits directly. A user `Drop` implementation or a library value that acts outside
memory requires unwinding. Examples include buffered output (`BufWriter` and `LineWriter`),
`File`, `Child`, and guards that restore temporary state. The scan checks expanded impls
and library identifiers, including imports under aliases. It ignores strings and comments.
An unrelated item with the same name can conservatively enable cleanup.

On the main thread, follow owning fields and type arguments through aggregates, closures,
generics, `Box`, `Vec`, and `Rc`. Include dynamic destructors, shared counts and borrow
guards that another destructor might inspect. Skip ordinary memory reclamation when the
process will exit. A frame with no cleanup needs no per-call drop table. It still needs
one frame descriptor to restore the caller's stack and saved registers. The low bit of
its start address marks a range ending at the cold restore code. Caller locations, when
needed, still use exact return addresses.

With `thread::spawn`, `thread::scope` or `catch_unwind`, execution can continue after
a panic. Preserve all cleanup in that case, including freeing plain memory. Repeated
panicking workers must not leak allocations. A second panic in a destructor during
cleanup prints the non-unwinding panic diagnostic and aborts.

Lowering adds a branch after each protected operation. Its condition is the compiler intrinsic
`Landing`. This is an exceptional edge for liveness and register allocation. Neither generator
emits a test of the condition. The return PC selects the exceptional successor, and the ordinary
path goes to the continuation. Cold code restores the allocator's reloads and constants and
performs that edge's moves before entering a drop chain. `Resume` goes to the frame's cold
epilogue. The allocator treats protected traps as clobbering calls. Separate stubs preserve
the different live sets of traps at the same source position.

The daemon invalidates all lowered bodies and compiled code when the policy changes.
Workers inherit the policy and suspended tests restore it before linking. Keep separate
runtime images for the two frame layouts. `check` skips cleanup. Compiler tests can
force full cleanup or direct exit with `PON_TEST_UNWIND=1` or `0` in a private process.

A protected function can inline its callees, also those with pads: each `Resume` then goes to the
caller's pad for that call. Only a call that stands in a pad keeps such a callee out of line. Treat
the landing edge as a possible read of everything, which constrains loop carry and dead stores.
Do not hoist an operation that can trap. Control transformations that duplicate tests or move
a call away from its edge (threading, rotation, peeling and tail recursion) stay off in functions
with cleanup edges. The linker checks all call PCs against the generated map before removing
entries for imports and infallible runtime routines. The panic flag uses zero-fill memory after
the file image.

Record an exceptional successor at each potentially unwinding instruction. Bounds, checked arithmetic,
division, remainder and PanicBytes can each trap between changes to the live set in a single block.
A cleanup edge reads memory. Loop carry must write back before that point. Dead-store elimination,
hoisting and promotion must preserve the same observable values. Keep values needed for cleanup in
saved registers or stack slots. Share cold pads only for identical cleanup states. Verify before
linking that every emitted call or trap requiring cleanup has an entry, including runtime helpers.
Calls proved unable to panic need none. Never unwind through a foreign callback boundary.

A `Landing` ends its block and is for everything in it that can panic, which is one instruction.
Lowering puts earlier instructions without a pad into a block of their own, `clean::apart` keeps the
two from being joined, and a Landing whose block can no longer panic goes away. `IrFn::landings` and
`verify::landings` check this after lowering and after each pass, in builds with debug assertions.

Lowering tracks moves, partial initialization, temporary scopes and return places, and drops in
Rust order. During normal destruction of a collection advance the cursor before invoking each
destructor. If it panics, the pad destroys just the remaining elements and frees the buffer. A
second panic during cleanup aborts. Apply the same rule to partly built arrays and vectors.

What a destructor can see of a container after a panic is as in Rust. `clear`, `truncate` and `resize` set the
length before the first element goes away. Library code that moves elements does it through a guard, a struct whose
`Drop` leaves the container whole: `Gap` and `HashGap` (retain, dedup), `Hole` and `Mend` (heaps), `Keep` and `Rest`
(maps in order), `Later` (queues). Such a struct is in the list of `Types::loud_in`, and its first field is never 0.
As for every library type with a `Drop`, nothing else frees its fields. In a program without cleanup the older, shorter
code is used: `unwinds()`, `loud::<T>()`, `careful::<T>()` and `in_place::<(I, T)>()` are known when code is made, and only
the chosen side of such an `if` becomes code. `collect` frees what is left of the source before the results, but the
other way round where Rust would collect into the memory of the source (`Types::collected_from`).
`tools/panics.py` puts a panic at every step of 240 operations and compares with rustc.

Platform describes frame layouts and tables keyed by return PC. Encode addresses as image-relative
offsets in both files and memory images. The normal path needs no status test. On ARM64 capture x30
at panic entry for a frameless leaf. Each frame description gives the caller stack pointer, return
address and locations of saved x19–x28 and d8–d15. Restore them even when skipping a frame without
a pad. Mark thread boundaries explicitly. Abort with a diagnostic on an unknown PC.

The tables, as they are now:

- `CompiledFn::unwind` has a pair (return PC, where to go on) for every call in the code, in order, counted in bytes from the
  start of the function. Without a pad the second is the cold epilogue. `required_sites` in `pon_link/layout.rs` finds the calls
  again in the machine code and refuses a program where one is missing. Then it drops those that cannot panic: imports, the heap,
  `FindCaller`, `FormatF64`, `FormatInt`. A new runtime routine that cannot panic belongs in that list.
- The table in the file (`Target::UnwindTable`): the distance back to the start of the image, the number of entries, then entries
  sorted by PC. An entry is a PC and a pad, both from the start of the image. The top bit of the pad says that three more words
  follow: line, column, and the place of the function's line and file name, for `#[track_caller]`. A pad of 0x7fffffff means that
  there is only a position. If all calls of a function go to the cold epilogue, there is one entry for the whole function: its
  start with bit 0 set, and the epilogue, which also ends the range. That needs starts of functions to be even.
- The entry of the call of `main` has pad 0: the panic ends the program with 101. `Runtime::Attempt` has an entry of its own, for
  the edge of a thread or of `catch_unwind`.
- `Runtime::Unwind` is entered by a branch, with the return PC in LR, and FP and SP as they were in that frame at the call. It
  finds the entry and branches to the pad, which finds all callee-saved registers with the values from before the call. The cold
  epilogue gives the frame back, loads LR and the saved registers, and branches to `Unwind` again, so frames go one by one without
  any description of them. `Panic`, `PanicBytes` and `PanicBounds` leave in the same way (`propagate`). In code with cleanup they
  are therefore reached by a call or, from a function without a frame, by a branch with LR unchanged.
- `CFn::Resume` at the end of the pads becomes a branch to the cold epilogue.
- The state is in the block of the thread (`Runtime::Block`), or at `Target::Panicking` in a program without threads. Word 0 is 0
  without a panic, 1 when one begins, then the FP of the frame that cleans up. Word 1 is what word 0 was when the last panic began.
  A panic that reaches the frame in word 1 has left a destructor that was called during cleanup, and the program aborts. So a
  function with pads that is called from a pad needs a frame of its own: `Inliner::cleans` keeps the optimizer from inlining it.
- With threads, a panic also leaves a record of what it says (`record` in `pon_codegen/runtime.rs`), and `last_panic` in
  `threads.pon` makes a `Box<dyn Any + Send>` of it. The length given to `PanicBytes` has the bit `pon_ir::LASTS` if the text is
  part of the program: that gives a `&str`, any other a `String`. The routine must clear the bit before it prints.
- In a library type with a `Drop`, a first word of 0 means that the value was moved. A number that can be 0 cannot stand there.

Run the hook once per panic with thread name and position. Keep unwinding state and the owned payload
local to that thread. Guard drops poison locks. A scope joins all children before destroying any
borrowed parent data, even on a main-thread panic. After cleanup main exits with status 101. At a
worker boundary publish Err and signal completion. The joiner takes ownership of the payload. If
the handle was detached, the last owner of the completion record frees it, whichever finished first.

## Heap of release programs
`pon_codegen/heap.rs`, written in machine code and linked only into programs that allocate. Debug programs use the system's.

- Up to 2048 bytes: 128 sizes, 16 bytes apart, a list of free blocks for each, cut from units of 8 KB. Getting or freeing a
  block is a few instructions without a frame. Larger blocks are the system's, whose `realloc` can grow in place or move pages.
- No bytes count as one, so that they have an address too. That is decided where large sizes go, not on the short path.
- Units lie in a window of 32 GB of addresses, mapped in pieces of 128 MB. The system may put its own blocks between them, so a
  byte for each unit says whether it is ours, and its size. An address in the window alone proves nothing.
- Units with only free blocks go to other sizes. They are searched for each time a quarter of the units in use, plus 16, were taken.
- The state is zero-filled memory after the program, so there is nothing to set up, and each program under `pon run` has its own.
- These calls overwrite only x0, x1, x16, x17, the flags and the float registers C may overwrite; `pon_emit` keeps values in the others.
- With `PON_SYSTEM_MALLOC` in the environment, whatever its value, everything goes to the system. `pon_fuzz` sets it, so its guard
  sees every block of a release build too, but sizes up to 2048 rounded up to 16 bytes: writing less than 16 bytes past the end
  shows only in debug builds. The linker refuses a program that also calls the system's `realloc` or `free` directly.
- With threads, each would need its own lists and units, with their state found through a thread register instead of at a fixed place.
  A block freed by another thread would have to go back to its owner, for example over an atomic list for each unit that the owner empties.

Tried and not kept: large growing blocks in their own addresses (no fewer cycles, up to 1.5 times as many from 256 KB to 3 MB);
sizes up to 1024 or 4096 and units of 4, 16 or 32 KB; the size as an argument of `free` (no shorter); one mapping for the whole window
(62 million instructions for 8 TB).

Both kinds of programs import only the C functions they call: each import costs a start about 50,000 instructions.

## Machines

Pon runs on macOS and Linux (glibc 2.17 or newer) on ARM64 and x86-64. `pon build --target TRIPLE`
writes programs for the other machines without their tools. The system calls stand in
`sys_darwin.pon` and `sys_linux.pon`, and what both have in common in `unix.pon`. Both Mac architectures use the same Mach-O writer.
It lays out segments and chained fixups in 16 KiB pages on Apple silicon and 4 KiB pages on Intel.
The Intel Mac imports use the `$INODE64` versions of the Darwin file and directory functions
so the same structure layouts work on both. The in-memory runner uses the host's page size and imports.

One case where rustc itself differs between machines:
`min` and `max` of `-0.0` and `0.0`. Pon takes `-0.0` as the smaller one on every machine.

Windows 10 and newer on x86-64 (`x86_64-pc-windows-msvc`) has all of the library that the other systems have. Programs for it can be
written on any computer, with the same bytes.
- The background process is found at a named pipe (`place_windows.rs`), whose name has the user, the rights of the process (one of an
  administrator is another one), PON_SOCKET_DIR and the build of the compiler in it. Windows gives a name to one process and takes it
  back when that ends, so there is no file that could be left behind. Only the user may open it, and both ends look who is at the other one.
  The command sends the text of the file along. A program is started by the command itself, tests by the background process, in the folder and with the
  variables of the command (`daemon_windows.rs`). It has a console that nobody sees, for what tests start. It leaves the job of the command, and is not
  started if that is forbidden and the job may wait for it. It cannot run from a copy of `pon.exe` without looking like malware, so it keeps that file in use.
- `pon run` and `pon test` write the program as a file into a new folder in the one for temporary files, start it and remove it
  (`pon_link/src/image_windows.rs`). A job ends all of them if Pon is ended. Every `pon test` has a folder of its own, where the command
  that asks has its temporary files. Those of a killed Pon are removed by a later background process; it knows them by a number at the end of
  the name and touches nothing else. `pon test` builds the number of a pipe into the program, to
  which a panic writes its message once more. `sys_windows.rs` waits for pipes and processes as the queue of the other systems does.
- The library has its own files there: `windows.pon` for the rules of paths and how things look, `sys_windows.pon` for the calls. Texts of the
  system are UTF-16; an `OsString` keeps them as UTF-8 in which half of a pair may stand alone, as Rust does.
- `pon_link/src/pe.rs` writes the executable itself. It needs only `kernel32.dll` and `ucrtbase.dll`, which belong to Windows.
- Pon's code keeps the calling convention of System V there too, so both code generators, the runtime and the allocator are those of Linux.
  Each `Import` is a small function of ours in `pon_codegen/src/x64/win.rs` that calls Windows in its own convention. A program gets
  only those that it uses. Code that Windows calls (a handler for faults, the start of a thread) will need one for the other direction.
- `stdout` and `stdin` are buffers of our own, laid out as those of glibc: the C library of Windows cannot send lines out as they end.
- The section `.pdata` tells the system about frames: every function of ours keeps `rbp`, so one description of 8 bytes does for all.
- Other programs: `sys_windows.pon` finds the file, quotes the arguments (batch files have rules of their own) and gives the child only the
  three handles meant for it. Our ends of its pipes are overlapped, so that `output` can read two at once without threads.
- Networking: `sys_windows_net.pon` stands for `sys_net.pon`. A program that uses it needs `ws2_32.dll` too.
- The stack has 8 MiB, as on Linux; programs of rustc have 1 MiB there.
- The manifest in each program asks for UTF-8 in every function of the system with narrow text. Windows before 1903 does not know that.

## Testing a change

Run `./quick.sh` from the repository root for a warm check on Apple silicon.
It requires rustc for the differential tests. It runs diagnostics, verdicts,
literal results, math and regression programs, then samples both code generators'
comparisons and the optimizer's divisions (including negative divisors).
Run `cargo test --workspace` for the full matrices and the other suites.

## Programs of several files

A file is a module, a program has one table of names, one `Sigs` and one engine, and nothing after the scanner knows of files except
to say where something stands.

- **Finding them** (`files.rs`, `crates/pon/src/files.rs`). `asks` lists the `mod name;` of a text. The driver reads those files, and those that they
  ask for, and puts all texts one after another into one, with `Parts`: where each begins, and which file each `mod name;` means. So a position
  tells the file, and the largest program has 2 GB. A file that is missing, there twice or no text is an error at the `mod`.
- **Noticing changes** (`Disk`). The background process keeps the texts and asks for size, times and number of each file. It believes them only if the last change
  was long enough before it read the file. A file that it cannot read is left to the client, which may be allowed more.
- **Reading them** (`scan/kept.rs`). As in a file with `mod`, each is read twice: once to learn its names, and once more, with the table of all names, to
  say what its declarations mean. Both are kept with positions and numbers of modules that count from the beginning of the file; modules around the file have
  numbers of their own, by how deep they are. The first reading depends on the text and the path of the module. The table is made again if a first reading says
  something new to it. The second depends on the table as well: a file is read again if a word in it means something else than before (`Modules::renamed`).
  A whole program from nothing goes the same way with nothing kept, so the random tests that compare the two test the cache.
- **What it costs.** With 100 files and 27,000 lines, another body reads one file twice and copies the items of the others, about a tenth of reading all. A new function
  also makes the table again. Searching the text for names whose meaning changed (`Names::places`) takes many bytes at a time.
- **From where something is seen.** `Item`s have the number of a module. A field has a count (`FieldSig::open`): so many modules further out than
  its struct, which does not change when other modules come or go.
- **Macros in several files** (`macros/several.rs`). A file is expanded where its `mod name;` stands, depth first: it is given the macros that are known there,
  and with `#[macro_use]` they know its own after it. Those with a path (`#[macro_export]`, `use name;`) are in one table that goes along. The result of
  a file is kept with all that it depends on: its text, what it was given, what was known after each of its own files, and whether something else
  was declared with a certain name. If all that is as before, nothing of it is read. For that, a macro has the same number as long as its definition has the
  same text. Two things are never kept: a file that asked for a variable or another file (`include_str!`), and anything after an error.
  A file in which no name of a macro stands, and which asks for no other file, is not read here at all; without any macro in the program this costs a search
  for these words in the files that changed. `Maps` has the way back from the new text for each file.
- **A definition that a macro made** and that another file calls loses its contexts, which mean nothing there (`Def::abroad`). If it had parts with
  several of them, a call in the other file is refused.

The linker already has a file for each function: `ProgramFn::file` counts in `Program::files`, and `Target::FnLine` leads to the line and to
the name of the file.

## Conditional compilation

`#[cfg(test)]` before an item is known to `scan`, `cfg!(debug_assertions)` in code is a value of the build. Everything else, and attributes that say nothing
in places that the rest of the compiler does not know, is an error first. Only then `parse/strip.rs` walks over the file with the strict grammar
(`parse/grammar.rs`, which also judges what a macro gets), and gives the text for one way to build it: what is not there and all attributes that say nothing are
replaced by spaces, so every place, line and column stays. So a file without them pays nothing. The engine remembers that a file needs it, and asks anew for
`--release` or not. A file in which something other than `#[cfg(test)]` depends on `test` has two texts, and `for_tests` checks the second.
The conditions are in `cfg.rs`; a condition is a set of ways to build. Which attribute may stand where comes from asking rustc for each pair.

## Declarative macros

`macros.rs` works on trees of tokens and hands the parser tokens, never text to be read again. A file without a macro of
its own takes no other way than before: a search for `!` after certain words decides that.

- **Reading.** The file becomes trees, in which a bracket holds what is in it. Bodies of functions without a `!` are left out.
- **Matching** (`macros/rules.rs`) follows rustc's `macro_parser`: all ways through a pattern at once, and a fragment only when
  no other way is left; more than one is an error. The real parser says where a fragment ends (`parse::fragment`).
  Items, types and paths have a small grammar of their own for this (`parse/grammar.rs`), also those in the blocks of other
  fragments: it knows what rustc knows before names have a meaning, so what a macro throws away is read completely too. If
  a token can begin a fragment and what follows is none, that is an error and no reason to try the next rule. What
  Pon's parser does not know is `unsupported`, for the same reason.
- **Output** goes into the text of the file in place of the call, as tokens with marks between them (`marks.rs`): groups
  without brackets for fragments and calls, contexts, and which tokens are of the file. The parser takes a group as one thing of its kind.
  So whatever is cut out of the text keeps all of that. Only the cold path of the lexer sees marks.
- **Names.** Each expansion adds a mark to the tokens of the macro, so a context is a list of expansions. A name means a local with the
  same context; where the macro was defined in the function, a `DEFINED` token says for which contexts the last mark goes
  away there. Locals, labels and names in format strings compare in one function, `Parser::sees`. Items, fields and methods
  compare by their spelling, as in Rust. Contexts are numbered in each function as they come, so that an edit elsewhere does not change it.
- **Items in blocks.** Each expansion has its own `fn`, `const` or `static` in a block (`macros/inner.rs`). The file has them side by
  side, so they get a number where the name is there more than once. If it is not sure what a name there means, it is refused.
- **Places.** A table leads from each token back to the file; what a macro made has the place of the outermost call. The place of an
  expression is joined from those of its parts while it is parsed, as in rustc (`parse/group.rs`): left side, operator, right side.
  The first part that a macro made decides; if all are of the file, it is the first of them there. What was a `$x:ident`, a
  `path` or a `block` counts as made by the macro, also a whole fragment on the left; an `expr`, `literal` or `tt` on the right
  counts as what is in it. Without marks in the text nothing of this runs. `Map::positions` replaces the places in the IR and
  `Map::report` those of errors. The engine compares places as well as text before it uses old code again.

rustc's limit of 128 macros in each other counts its own too (`builtins::levels`).

Refused with a message: rules for attributes and `derive`, `${..}`, `$$`, `macro` 2.0, attributes before a call that change something,
a macro that is only for tests and is called elsewhere, types and traits declared in a function by several expansions, names that Rust calls ambiguous, and too much or too deep expansion.

`cargo test -p pon_front --test features macro` runs the tables, `cargo test -p pon_front --test macro_fragments -- --ignored`
compares for every kind of fragment which rule fits with rustc, and `cargo test -p pon --test e2e macro_oracle -- --ignored` compares runs.
