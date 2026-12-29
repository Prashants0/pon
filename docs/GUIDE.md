# Pon in one page, for AI agents

Pon is a subset of Rust (edition 2024) with its own very fast compiler. **Write plain Rust.** What Pon accepts means exactly
what it means in Rust, including overflow panics and borrow rules. What it does not support, it refuses with a clear error.

## Work loop

    pon check FILE.pon            # errors only
    pon run FILE.pon              # compile in memory and run
    pon run --release FILE.pon    # optimized
    pon test FILE.pon             # run the #[test] functions
    pon build FILE.pon -o OUT     # an executable

Every command takes milliseconds, so run it after each change. Add `--json` for errors as data. Many errors carry
an exact replacement (`= fix:`): apply it. Errors come in stages (names and types first, then borrows), so new ones may
appear after a fix. A program is one file.

## Use freely

- `fn`, `struct`, `enum`, tuples, `impl` with methods and associated functions, `const` for scalars and text,
  `#[derive(Debug, Clone, Copy, PartialEq, Eq)]`, `#[test]`.
- All integer types, `f64`, `bool`, `char`, `String`, `&str`, arrays, slices, `Vec<T>`, `Option<T>`, `Result<T, E>`.
- `match` with guards, nested patterns, ranges, `|`, `@`; `if let`, `while let`, `let .. else`, `matches!`; `?` between equal error types.
- `for` over ranges (`.rev()`, `.step_by(n)`), `&v`, `&mut v`, `v`, `.iter()`, `.iter().enumerate()`, `s.chars()`, `s.char_indices()`,
  `s.bytes()`, `s.lines()`, `s.split(..)`, `s.split_whitespace()`.
- References in variables, parameters and results, with elided or named lifetimes (`fn f<'a>(a: &'a str) -> &'a str`).
- `println!`, `print!`, `eprintln!`, `format!`, `panic!`, `assert!`, `assert_eq!` with `{name}`, `{:>8.2}`, `{:?}`, `{:08b}`.

Methods that work, besides the obvious ones:
- `Vec`, slices: `push pop insert remove swap_remove truncate resize append extend_from_slice swap reverse sort contains fill to_vec first last get
  get_mut binary_search starts_with ends_with join concat`. `sort` takes integers, `bool`, `char` and text, not `f64`.
- Text: `trim split_once strip_prefix strip_suffix find rfind replace repeat parse::<T>() starts_with ends_with push push_str insert
  to_ascii_uppercase chars().next() chars().nth(n)`; `char`: `is_ascii_digit() is_whitespace() to_digit(10)` and others.
- `Option`, `Result`: `is_some is_none unwrap expect unwrap_or unwrap_or_default take replace as_ref as_mut as_deref copied cloned ok_or ok err is_ok is_err`.
- Integers: `pow abs min max checked_add wrapping_mul saturating_sub rem_euclid ..`; `f64`: `sqrt powf abs floor round min max ..`.

## Not there yet, and what to write instead

| Instead of | Write |
|---|---|
| closures, `.map()`, `.filter()`, `.sum()`, `.collect()` | a `for` loop that pushes to a `Vec` or adds up |
| `v.sort_by(..)`, `sort_by_key`, sorting `f64` | an insertion sort of your own, or sort numbers with `v.sort()` |
| `HashMap`, `BTreeMap`, `HashSet`, `BinaryHeap`, `VecDeque` | a `Vec` of pairs and a small `find` function |
| `Box<Node>` | an index into a `Vec<Node>`, or a `Vec<Node>` as the field |
| generics, traits, `impl Display` | one function for each type; a method `fn text(&self) -> String` |
| references in fields or in a `Vec` (except `&'static str`) | an owned `String`, or an index |
| `use`, modules, nested functions | everything at the top level of the file |
| `u64::from(x)`, `x.into()` | `x as u64` |
| `std::mem::take(&mut v)` | `let old = v; v = Vec::new();`, or `.take()` on an `Option` |
| `x.is_finite()`, `x.is_nan()` | `x.abs() <= f64::MAX`, `x != x` |
| `(a, b) < (c, d)` on tuples | compare the parts |
| slice patterns `[a, b]`, constant arrays | `.get(i)`, a function that returns the array |
| `{:#?}`, `{:>width$}` | `{:?}`, a fixed width |
| `unreachable!()` | `panic!("..")` |
