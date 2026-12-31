# Pon in one page, for AI agents

Pon is a subset of Rust (edition 2024) with its own very fast compiler. **Write plain Rust.** What Pon accepts means exactly
what it means in Rust, including overflow panics and borrow rules. What it does not support, it refuses with a clear error.
A panic runs observable destructors, including the flush of a `BufWriter`.

## Work loop

    pon check FILE.pon            # errors only
    pon run FILE.pon              # compile in memory and run
    pon run --release FILE.pon    # optimized
    pon test FILE.pon             # run the #[test] functions; with --release as `cargo test --release`
    pon build FILE.pon -o OUT     # an executable

Every command takes milliseconds, so run it after each change. Add `--json` for errors as data. Many errors carry
an exact replacement (`= fix:`): apply it. Errors come in stages (names and types first, then borrows), so new ones may
appear after a fix. A program is a file and those that it names with `mod name;`: give the first one to `pon`.

## Use freely

- `fn`, `struct`, `enum`, `trait`, `impl`, `type`, `const` (tables too), `use std::..`, all of them also inside a `fn` or block; `#[test]`;
  `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]`.
- Tests: `#[test]`, `#[should_panic]`, `#[should_panic(expected = "part of the message")]`, `#[ignore]`, and `#[cfg(test)]` before any item.
  Ordinary code cannot use what is only for tests. One difference, on purpose: `run` and `build` also report errors inside such code, which rustc leaves out there.
  For `test`, as for `rustc --test`, ordinary code sees traits and `impl` blocks with `#[cfg(test)]` too; if that would change what it means, `test` reports an error.
- `#[repr(u8)]` and other integers for the numbers of an enum, `#[repr(C)]`, `align`, `transparent`; not `packed`. `#[allow(..)]`, `#[must_use]`, `#[doc(hidden)]`,
  `#[inline]`, `#[cold]`, `#[deprecated]` and the like are read wherever Rust allows them, also before fields, arms and statements and as `#![..]`, and
  change nothing. `#[track_caller]` on functions and methods that are called by name, not on those of traits, tests or functions used as values. `#[deny(..)]` and `#[forbid(..)]` only for `unsafe_code`, `unsafe_op_in_unsafe_fn`, `arithmetic_overflow`, `unconditional_panic`, `overflowing_literals` and the lints of `clippy::` and `rustdoc::`: Pon has no warnings that could be errors.
- `#[cfg(..)]` before anything that Rust allows it before (items, statements, blocks, fields, variants, arms, parameters, values in a list),
  `#[cfg_attr(..)]` and `cfg!(..)`, with `unix`, `windows`, `target_os = "..."`, `target_arch`, `target_family`, `target_env`, `target_vendor`, `target_endian`,
  `target_pointer_width`, `debug_assertions` (not with `--release`), `test`, `panic`, `not`, `all`, `any`. They are about the system that the program is built
  for (`--target`). `feature = ".."` and names that nobody sets are false. What is taken out must still have a form that Pon can read.
- Generics with bounds and `where`, `const N: usize`, `impl Trait` for parameters and results, associated types, operators
  (`impl Add for ..`), `impl Display`, `impl Iterator for ..`, `impl From<..>`, `dyn Trait` behind `&`, `&mut` and `Box`.
- Constants anywhere: `const N: usize = 4;`, tables, in traits and `impl` (`T::NAME`, `Self::MAX`), `static` for a table that is used in
  many places, `const _: () = assert!(N > 0);`. Their values can call `const fn`, with `while`, `if`, `match`, recursion and arrays; no `for`,
  `?`, closures or text that is made there, as in Rust. A `String` or
  `Vec` in a constant or `static` is empty (`Vec::new()`), and a constant with something to drop is a new value at each use, as in Rust.
- Modules: `mod shapes { .. }` with `pub`, `pub(crate)`, `pub(super)`, `pub(in crate::a)`, `use` of them with `*`, `as`, `crate::`, `self::`, `super::`, also
  in a function, and `#[cfg(test)] mod tests { use super::*; .. }`. What is private stays private, as in Rust.
- Modules in files of their own: `mod shapes;` is the file `shapes.rs` or `shapes/mod.rs` beside the first one, and in `shapes.rs` `mod round;` is
  `shapes/round.rs`, all as in Rust. The names can end in `.pon` too.
- Closures, `Fn`, `FnMut`, `FnOnce`, `Box<dyn Fn(i32) -> i32>`, function pointers.
- All integer types (`i8..i128`, `u8..u128`, `isize`, `usize`), `f32`, `f64`, `bool`, `char`, `String`, `&str`, arrays, slices, tuples, `Vec`, `Option`, `Result`, `Box`,
  references anywhere, also in fields (`struct P<'a> { text: &'a str }`).
- `HashMap`, `HashSet`, `BTreeMap`, `BTreeSet`, `BinaryHeap` with `Reverse`, `VecDeque`, `LinkedList`: with `entry`, `range`, `retain` and the other usual methods.
- Iterators with their usual methods: `map filter enumerate zip chain rev skip take windows chunks fold sum min_by_key collect ..`,
  `collect` into every collection, into `String` and into `Result<Vec<_>, _>`.
- `match` with guards, nested patterns, ranges, `|`, `@`, slice patterns; `if let` with `&&`, `while let`, `let .. else`, `matches!`.
- Labels: `'outer: loop`, `break 'outer value`, `continue 'outer`, `'found: { .. break 'found x; .. }`.
- `impl Drop`, for own types: values go away where and in the order they do in Rust, also those that the library keeps. A `HashMap` drops its entries in an order of its own.
- Errors: `?` with `From`, `Box<dyn std::error::Error>`, `map_err`, `ok_or`; `main` returning `ExitCode`, `Result<(), E>` or `Result<ExitCode, E>`, and `std::process::exit`.
- Arithmetic that surely overflows, divides by zero or reads past the end is an error, as with the lints of rustc that are errors by default
  (`arithmetic_overflow`, `unconditional_panic`): with constants, and with variables that surely hold a known number there. `#[allow(..)]` on a function
  turns it off. Known fields of structs and tuples in variables are not followed; there the program panics when it gets to that place.
- `println!`, `print!`, `eprintln!`, `format!`, `write!`, `panic!`, `assert!`, `assert_eq!`, `unreachable!`, `todo!` with `{name}`, `{:>8.2}`,
  `{:>width$}`, `{:?}`, `{:#?}`, `{:x?}`, `{:08b}`, `{:e}`, `{:E}` (`LowerExp`/`UpperExp` as trait bounds or own impls are not supported).
- Implement `std::io::{Read, Write, BufRead}` or use them through generic parameters and trait objects.
  Use `stdin`, `stdout`, `Cursor`, `BufWriter`, `BufReader` and `io::Result` with `?`.
- Open files with `File` or `OpenOptions`. Use `std::fs` to read, write, copy, rename, inspect and remove files and directories.
  Paths use `Path`, `PathBuf`, `OsStr` and `OsString`.
- On macOS and Linux, use `std::thread::spawn` for owned data and `std::thread::scope` for borrowed data.
  A scope waits for its children before it returns. Use `join` to wait for thread-local destructors as well.
  The library includes `Arc`, locks, condition variables, barriers, one-time initialization and bounded or unbounded channels.
  Use `thread_local!` with simple `static` declarations at module level. The generated keys support method calls.
- Catch a panic with `std::panic::catch_unwind` and resume it with `resume_unwind`. For an explicit assertion,
  pass `AssertUnwindSafe(|| ...)` directly to `catch_unwind`. Threads and panic catching on Windows are unsupported.
- Measure elapsed time with `Instant`, read the clock with `SystemTime`, or pass a `Duration` to `std::thread::sleep`.
- Pass arguments with `pon run FILE.pon -- ARG ..`. Use `std::env` for arguments, variables and the working directory.
  Use `args_os` to preserve non-UTF-8 arguments. During `pon run`, `current_exe()` identifies the Pon runner.
  Build an executable when a program needs to start another copy of itself.
  Launch child processes with `Command`, redirect their streams with `Stdio` and check their `ExitStatus`.
  Programs that can launch children run in the client's terminal session even when the daemon compiles them.
- `Rc`, `Weak`, `Cell`, `RefCell` (`Rc<RefCell<Node>>`), `PhantomData`, `i64::from_str_radix`.
- `std::mem::{take, replace, swap}`, `std::cmp::{max, min, Ordering, Reverse}`, `sort_by`, `sort_by_key`, `sort_unstable`, `f64::total_cmp`.

### Macros

`file!`, `line!`, `column!`, `module_path!`, `concat!`, `stringify!`, `include_str!`, `include_bytes!`, `env!`, `option_env!`, `compile_error!`, `cfg!`, `dbg!`, `vec!`, `matches!`,
`format_args!` and those for printing, asserting (`debug_assert!` too) and stopping are there, with `(..)`, `[..]` or `{..}` and also as
`std::name!(..)`. Not there: `include!`, `thread_local!`. Macros of your own work as in Rust: all kinds of fragments, repetitions, macros in macros, names that do not
mix with those of the caller, `#[macro_use]`, `#[macro_export]`, `$crate` and `use name;`, also from one file to another. Not there: rules
for attributes, procedural macros, a macro that a `use m::*` brings (write `use m::name;`), a `mod name;` for a file that a macro makes, `crate::name!()` in a file that stands before the one that has the
macro (put that `mod` first, or write `#[macro_use]` before it). What Pon cannot do surely right gives the error `unsupported` at the call.

## Not there yet, and what to write instead

A name that Rust has and Pon does not gives the error `unsupported`; `unknown-..` means that Rust does not have it either,
or that a `use` is missing.

| Instead of | Write |
|---|---|
| a constant of a type with an `impl Drop`, a `String`, a `Vec` or a function in it | a function that makes the value, or a `match` that calls the functions |
| in a `fn`: an item or a `mod` after a comment in the same line, or in the value of a constant; in a file with modules, a `use` in such a place too | the comment above it; the item before the constant |
| a `move` closure that takes a part of a value with an `impl Drop` by a pattern | `let` before the closure |
| something of your own with the name `std` or `core`, `use std;` or `use core;` in any form: these names always mean the library | another name; the whole path `std::..`, which needs no `use` |
| `#[cfg(test)] mod tests;` without the file `tests.rs`, also for `run` and `build`, where rustc does not look for it | the file, even if empty |
| `#[path = ".."]` before a `mod`; other crates (`Cargo.toml`) | the file where `mod name;` looks for it; their code in a module |
| in one module, one name for a type and something else that both stand there (a `use` may bring one of them), or a `pub fn` with a private type in it | two names; `pub` for the type |
| calling a method of a trait when two `*` bring different traits of that name (`use a::*; use b::*;`): the error is `ambiguous`, where rustc takes one of them and warns | a `use` that writes out which one is meant: `use a::Shape;` or `use a::Shape as _;` |
| `use E::*` where another `E` stands further out or comes with a `*`, if this one was itself brought by a `*` or has `#[derive(..)]`: `ambiguous`, as in rustc | `use self::E::*` or `use crate::E::*` |
| a name that two `*` bring to a module `m` as different things, one of them with `#[derive(..)]`, is `ambiguous` wherever one of the two could be seen; for rustc it can be seen only where that is which comes first | a `use` in `m` that writes out which one is meant |
| `use m::*` where `m` has a private type with `#[derive(..)]` and gets another of that name from a `*` | a `use` that writes out the names |
| `use Option::Some as S`: the names `Some`, `None`, `Ok` and `Err` in a `use` | the names themselves; they are known everywhere |
| `x as Name` where `Name` is another name of a reference, a `fn` pointer or a `Box`, and `x as T` where `T` is no number, `bool`, `char` or pointer but the type that `x` has, as a tuple | the type itself after `as`, or `let y: Name = x;` |
| a `struct`, `enum`, `trait` or `impl` that a macro puts into a function, used more than once | the item outside of the function |
| `#[derive]` macros and attributes of your own | the code itself, or a `macro_rules!` |
| `static mut`, `unsafe trait`, an `unsafe fn` in a trait or as a value | functions, `&mut` for what changes, a closure with an `unsafe` block |
| `size_of` of an enum with fields, or of a type with an `impl Drop`, `transmute`, raw pointers to slices | the size as a number, `to_bits` or a cast of a pointer, an address and a length |
| `Cow` | `String`, `Vec<T>` |
| `ne`, `lt`, `max` or `nth`, `count` in an `impl` of `PartialEq`, `PartialOrd`, `Ord`, `Iterator` | only `eq`, `partial_cmp`, `cmp`, `next` and `size_hint` |
| a function whose parameters need more than 8 registers (a `&str`, slice, `i128` or `u128` needs 2) | a struct for some of them |
| `capacity()` of a `String`, of a map or of a list of single bytes, of maps or of a type with its own `Drop`, `LowerExp`/`UpperExp` bounds or impls | nothing like it; leave it out |


## Raw pointers

Use `*const T` to read and `*mut T` to read or write a sized value. A matching reference can
supply a pointer. Only a mutable reference can supply a mutable pointer.

```rust
let mut count = 0i32;
let p: *mut i32 = &mut count;
unsafe { *p += 1; }
assert_eq!(count, 1);
```

Dereferencing requires an `unsafe { ... }` block. The caller must ensure the address is aligned,
live and valid for the access, and respect existing references. A read by value requires `Copy`.
Ordinary borrowing and type checks still apply inside the block.

A `&mut` that becomes a pointer is borrowed for a moment, as in `&mut *x`, so nothing else may
borrow `x` at that point. A pointer itself keeps no borrow.

Pointers support equality, order, `Hash`, `Default` (null), casts to and from every integer type,
`as *const _`, `addr`, `is_null`, `cast`, `cast_const` on mutable pointers and `cast_mut` on constant pointers. A
reference to an array can become a pointer to its first element. `{:p}` and `{:?}` print the address;
`{:p}` also takes a reference to a sized value, a `Box` or an `Rc`. Use `std::ptr::null` or `null_mut` for a
null pointer. Casting a pointer does not grant permission to write through it.

`std::ptr` and the methods of pointers have `add`, `sub`, `offset`, `offset_from`, `read`, `write`, `copy`, `swap`,
`replace`, `drop_in_place`, `as_ref` and `as_mut`, and there are `NonNull`, `ManuallyDrop`, `MaybeUninit`, `mem::forget`,
`Box::into_raw`, `Box::from_raw`, `Box::leak`, `slice::from_raw_parts`, `Vec::set_len` and `Vec::from_raw_parts`.
Your own `unsafe fn` and `unsafe impl Send` or `Sync` work as in Rust.

`std::cell::UnsafeCell<T>::get` returns a mutable raw pointer through a shared reference. You
must still prevent data races and conflicting references. With exclusive access, use `get_mut`
or consume the cell with `into_inner`.

`std::sync::atomic::AtomicPtr<T>` stores a `*mut T`. Loads, stores, swaps and compare-exchange
operations synchronize access to the pointer. Dereferencing a pointer loaded from an atomic still
requires `unsafe` and a live pointee. `fetch_ptr_add` and `fetch_ptr_sub` count elements.
`fetch_byte_add` and `fetch_byte_sub` count bytes.
