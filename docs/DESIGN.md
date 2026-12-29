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
- Types: `i8 u8 i16 u16 i32 u32 i64 u64 isize usize f64 bool ()`, structs and fixed
  arrays `[T; N]` of these, nested as deep as wanted.
- Items also include `struct Name { [pub] field: T, .. }` with
  `#[derive(Clone, Copy, Debug, PartialEq)]` in any combination, `impl Name { .. }` with
  methods (`self`, `mut self`, `&self`, `&mut self`) and associated functions, `Self`, and
  `const NAME: T = <constant expression>;` for scalars.
- Struct literals (with shorthand `x`; no `..base`), field access and assignment, array
  literals `[a, b]` and `[v; N]`, indexing with a usize, `.len()`, `==` and `!=` on structs that derive
  PartialEq and on arrays, `.clone()`.
- `for i in a..b` and `for i in a..=b` over integers; `for x in array` when elements are Copy.
- `f64`: arithmetic, comparisons, `as` to and from integers, literals like `1.0`, `1e-3`,
  `2.`, `1_000.5f64`, methods `sqrt abs floor ceil trunc round powf sin cos tan atan2 exp ln log2
  log10`, and the constants `f64::MAX MIN INFINITY NEG_INFINITY NAN EPSILON`, `std::f64::consts::PI`
  and `E`. Integer types have `MAX` and `MIN`. The sign and payload of a NaN are unspecified.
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
- `std::process::exit(code)`.
- `enum`, `match`, `Option`, `Result`, `?`, tuples: see "Choices".
- Left out: iterators and closures beyond the `for` forms below, `f32`, 128-bit integers, generics (except the built-in types), traits, `Box`, modules,
  labels, closures. Unsupported syntax gets the code `unsupported` and
  names the feature.
- Also left out for now: slice patterns, constants that are not scalars or text, `<` on tuples and arrays, references to references, `?` between
  different error types, nested functions, `use`, `as _`, `Vec::<T>::new()`, `..base`, `unreachable!`, `drop`, `{:#?}`, returning a
  reference to a constant (`&0`).
- Checks Rust makes that Pon must make too: types, mutability, use of undeclared or
  uninitialised or moved names, borrow conflicts, private or missing fields, missing return values, `break` outside a loop, literals out of
  range. Constant expressions rustc denies by default (such as `255u32 / 0`) may be
  accepted and panic at run time.

## References

- `&T`, `&mut T`, `&[T]`, `&mut [T]`, `&str` may be the type of a parameter, a variable, a result, a part of a tuple,
  and what an `Option` or `Result` holds. Not of a field of a struct or enum, nor of an element of an array or `Vec`.
- `&place` and `&mut place` are expressions like any other. A method call borrows its receiver by itself, as in Rust. A
  reference may be passed on (Rust reborrows it), read and written through (`r.x`, `r[i]`, `*r`), and compared by value
  where Rust allows it. `&T` is Copy, `&mut T` moves. A variable `mut r: &T` may be made to refer to something else.
  `&[T; N]` turns into `&[T]` where that is wanted.
- **How long a borrow lasts** is decided as in rustc (NLL), within one function and never less strictly:
  - Every variable whose type holds a reference has a set of loans: all the borrows that any assignment to it, anywhere
    in the function, may put there, directly or through other variables. One set for each variable, whatever its type.
  - A loan is active wherever a variable that has it may still be used later (liveness over the graph of `flow.rs`), and
    until the end of the statement or call for a value that is in no variable.
  - While a loan is active its place may only be read, or for `&mut` not be used at all; also not moved, overwritten, or
    left behind at the end of its scope. A temporary value ends with its statement, except where Rust extends it
    (`let r = &String::new();`).
  - Where rustc is subtler (two-phase borrows, loans that end by assignment), Pon may refuse, never accept, what rustc refuses.
- **Results.** A result with a reference borrows from the parameter Rust's elision rules name: `self` if it is a reference,
  otherwise the only parameter with a reference. Functions may also name lifetimes, `fn f<'a>(a: &'a str, b: &'a str) -> &'a str`,
  without bounds. The caller sees only the signature: the result has the loans of every argument with that lifetime. The
  body may return only what comes from those parameters, or is `'static`.
- A parameter `&mut T` where `T` itself holds references is refused, since a call could then hide a loan in it.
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
- **Layout:** a number for the variant (U8; U32 beyond 256 variants), then the fields. A field shares memory with a field of
  another variant only if both are made of the same scalars at the same distances, so memory is never read as another type than it was
  written with. Nobody can observe it. Scalars that a variant does not have may be unset; they may be copied, not used.
- A `match` becomes branches on that number, and tests nothing twice.

## Growing values

- `Vec<T>` for every `T` that may be a field, also itself. `Vec::new`, `with_capacity`, `from([..])`, `vec![a, b]`, `vec![v; n]`,
  `push`, `len`, `is_empty`, `clear`, `truncate`, `resize`, `insert`, `remove`, `swap_remove`, `append`, `extend_from_slice`, `clone`,
  indexing, `==`. Slices, arrays and vectors: `swap`, `reverse`, `sort`, `sort_unstable`, `contains`, `fill`,
  `copy_from_slice`, `to_vec`, `len`, `is_empty`, `starts_with`, `ends_with`, `concat` and `join` for text.
- `String`: `new`, `from`, `with_capacity`, `to_string` (on text and scalars), `to_owned`, `push`, `push_str`, `insert`, `insert_str`, `+`, `+=`, `len`,
  `is_empty`, `clear`, `truncate`, `clone`, comparisons with text, `contains`, `starts_with`, `ends_with` (text or char),
  `trim` and its `_start` and `_end` forms, `repeat`, `replace`, `to_uppercase` and `to_lowercase` only as their `to_ascii_` forms. Cutting inside a character panics as in Rust.
- `capacity`, addresses and anything else that shows how memory is managed are refused.
- A vector or String is three Usize: address, capacity, length. An empty one owns nothing. Growing doubles
  the capacity, so `push` is constant on average.
- Values are freed when Rust would drop them: at the end of the scope or statement, when overwritten, when an owner is
  dropped; with a flag where a move happens on some paths only. A panic or `exit` frees nothing.
  Since no `Drop` can be written, nobody sees the order, but every program that ends normally must have freed everything.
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

- Struct layout: fields in declaration order at their natural alignment, size rounded up to the largest
  alignment. Nobody can observe it. Bool is one byte.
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

## Pipeline

`scan` (whole file) -> `lower_fn` per function -> `compile_fn` per function ->
`pon_link` (whole program). `crates/pon_ir/src/lib.rs` is the exact contract.

| Crate | Job |
|---|---|
| `pon_ir` | Shared data types only |
| `pon_front` | Lexing, parsing, checking, lowering |
| `pon_codegen` | IR to ARM64 |
| `pon_link` | Mach-O files, code signatures, running from memory |
| `pon` | Command line, background process, incremental cache |
| `pon_fuzz` | Random programs compared against rustc; speed tests |
| `pon_ssa` | The optimizer's representation, a verifier, and interpreters that define what both representations mean |
| `pon_opt` | `IrFn` to optimized SSA, including inlining |
| `pon_emit` | Optimized SSA to ARM64: selection and register allocation |

## Command line

`pon check|build|run|test FILE.pon [-o OUT] [--json] [--time] [--no-daemon]`, `pon stop`.
Exit codes: 0 success, 1 compile errors or failed tests, 2 bad usage or internal error;
`run` returns the program's own code.

## Incremental builds

A background process per user keeps, per file: item texts, signatures, callees and
compiled code. After an edit it scans the file, redoes functions whose text or callee
signatures changed, lays the program out again and runs it from memory. `--no-daemon`
does the same work from nothing and must give identical results.
The background process also keeps one process ready that has nothing to do yet: it gets the next
program and starts it, which saves half of the time that starting a process takes.
`test` reruns only tests that can reach a changed function.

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
- **Passes, in order:** inline small functions bottom-up; build SSA with folding; one
  walk in dominator order for value numbering, simplification, facts from branches
  and value ranges (which remove overflow checks); dead code and control-flow cleanup
  with loop rotation; hoisting out of loops, limited by register pressure; division by
  constants; conversion of small branches to selects.
- **`settle`:** a value put together in a slot and then copied is put together where it goes
  right away, the place for a function's result (`Promise::out`) included, if no byte of the two is in
  use at the same time. Its work is limited, so that huge functions stay fast to compile.
- **`group`** runs last, with `--release` only: simple loops over arrays work on 16 bytes at a time
  (`Op::Packet`), sums of `u32` into 64 bits on 128 bytes, and sums of decimals are unrolled in their order, so that every bit stays the same.
- **Back end:** instruction selection, then a register allocator with live-range
  eviction and copy hints. Allocation quality is the largest single gain.
- **Left out until measurements ask for them:** vectorization beyond `group`, general unrolling,
  instruction scheduling, profile guidance.
- **Heap:** the parts of a vector stay in registers through loops where aliasing rules allow it (`Promise` in
  `pon_ir`); the first turn of a loop may be split off so that checks and loads can leave it (`peel`).
- **Memory:** slots whose address does not escape become scalars, after inlining (`promote`),
  and a place that a loop reads and writes is kept in a register (`carry`). Loads are
  shared and stores forwarded within what `Op::writes` allows.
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
