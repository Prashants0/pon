<img src="assets/icon.svg" width="64" height="64" alt="">

# Pon

**Rust that compiles in milliseconds, made for AI agents.**

Pon is a compiler for a large part of Rust. You write ordinary Rust, and Pon checks, runs, tests and
builds it with a code generator, an optimizer and a linker of its own. It does not use LLVM.

- **Nothing new to learn.** Every Pon program is a valid Rust program with the same meaning.
- **Very fast answers.** A program of 3,000 functions builds in about 7 ms, and an edit to it in about 3 ms.
- **Fast programs.** `--release` code runs about as fast as code from `clang -O2` and `rustc -O`.
- **Errors for programs to read.** Each has a fixed code, an exact place and often an exact repair, as JSON if you like.

> **Early version.** Pon works on Macs with Apple or Intel chips, on Linux and on Windows, it takes no packages from crates.io, and parts of Rust are missing.
> It has known faults, among them a few programs that Rust refuses and Pon accepts. Do not use it for anything important yet.

## Start

You need [Rust](https://rustup.rs) 1.100 or newer to build Pon itself, and one of these:

- a Mac with an Apple or 64-bit Intel chip and Apple's command line tools (`xcode-select --install`),
- Linux on a 64-bit ARM or Intel/AMD computer, with glibc (Debian, Ubuntu, Fedora, Amazon Linux and others),
- Windows 10 or newer on an Intel/AMD computer, with the C++ build tools that Rust asks for. Use `pon stop` before
  you replace `pon.exe`: Windows refuses that while the background process runs.

```sh
git clone https://github.com/Prashants0/pon
cd pon
cargo install --path crates/pon
```

Then run an example:

```sh
pon run examples/shapes.pon
```

```text
2 shapes with an area of 7.14
[("be", 2), ("not", 1), ("or", 1), ("to", 2)]
```

## Your first program

Save this as `hello.pon`:

```rust
fn greet(name: &str) -> String {
    format!("Hello, {name}!")
}

fn main() {
    println!("{}", greet("world"));
}

#[test]
fn greets_by_name() {
    assert_eq!(greet("Ada"), "Hello, Ada!");
}
```

| Command | What it does |
|---|---|
| `pon check hello.pon` | reports errors, runs nothing |
| `pon run hello.pon` | compiles in memory and runs |
| `pon run --release hello.pon` | the same with optimized code |
| `pon test hello.pon` | runs the `#[test]` functions, with `--release` optimized |
| `pon build --release hello.pon -o hello` | writes a program that runs without Pon |
| `pon build --target x86_64-apple-darwin hello.pon -o hello` | writes a program for an Intel Mac (`aarch64-apple-darwin` for Apple silicon) |
| `pon build --target aarch64-unknown-linux-gnu hello.pon -o hello` | writes a program for Linux, on a Mac too (`x86_64-unknown-linux-gnu` for Intel/AMD); `x86_64-pc-windows-msvc` for Windows |
| `pon stop` | ends the background process |

The first command starts a small background process that remembers what is compiled already, so only what you
change is compiled again. It ends by itself after 30 idle minutes. `pon help` shows all options.

## Errors

```text
error[missing-mut]: `total` is changed here, but is not declared `mut`
 --> fix.pon:3:5
  |
3 |     total += 2;
  |     ^^^^^^^^^^
  = fix: declare it `mut`
         at 2:9 insert `mut `
```

With `--json`, the same error is one line of data. A tool applies the repair by replacing the bytes from `start` to `end`:

```json
{"type":"error","code":"missing-mut","message":"`total` is changed here, but is not declared `mut`","file":"fix.pon","start":35,"end":45,"line":3,"column":5,"fix":{"description":"declare it `mut`","start":20,"end":20,"replacement":"mut "}}
```

## Use it with an AI agent

Put this into the instructions of your agent (`AGENTS.md`, `CLAUDE.md` or similar), together with
[docs/GUIDE.md](docs/GUIDE.md), which has all of Pon in one page:

```text
Write programs in Pon: plain Rust (edition 2024) in a file that ends in .pon, with modules in files of their own (`mod name;`) if it gets long.
After each change run `pon check --json FILE.pon`, apply the `fix` of each error, then run `pon test FILE.pon`.
An error with the code `unsupported` means that Rust has it but Pon does not yet: write it another way.
```

## What works

| Works | Not yet |
|---|---|
| structs, enums, `match`, generics, traits, `dyn`, closures, iterators, `macro_rules!` | procedural macros |
| ownership, borrowing and lifetimes, checked as in Rust | threads, `async`, `unsafe` |
| `Vec`, `String`, `HashMap`, `BTreeMap`, `VecDeque`, `BinaryHeap`, `Rc`, `RefCell` | packages from crates.io |
| packages of your own: a `Cargo.toml` with programs, libraries, features and tests, and what they need by `path` | `build.rs` |
| all number types, formatting, `Result` and `?`, constants, modules, also in files of their own | Windows on ARM |
| files and folders, time, networking (TCP and UDP), other programs, arguments, standard input and output, tests | the web |

Everything on the right is planned. A few things differ from Rust on purpose, for example that a panic runs no
`drop`. [docs/GUIDE.md](docs/GUIDE.md) lists them, and what to write instead of what is missing.

## Speed

Measured on an Apple M4 on 28 December 2026:

| 3,000 functions, whole build | Without optimizer | Optimized |
|---|---:|---:|
| **Pon** | **6.9 ms** | **12.9 ms** |
| clang | 424 ms | 1,680 ms |
| rustc | 890 ms | 6,840 ms |

The optimized programs were compared on 27 small benchmarks: Pon's took 0.90 times the processor time of `clang -O2`,
and `rustc -O` took 1.05 times. Not every program wins: the furthest behind needed 1.5 times as long as clang.
How this was measured is in [docs/DESIGN.md](docs/DESIGN.md).

## How it works

```text
hello.pon -> pon_front -> pon_ir -+-> pon_codegen ------------------------> pon_link -> run, or a file
             reads and            |   machine code at once                    ^
             checks               +-> pon_ssa -> pon_opt -> pon_emit ---------+
                                      --release: optimizer, then machine code
```

| Folder | What is in it |
|---|---|
| `crates/pon` | the `pon` command and its background process |
| `crates/pon_front` | reading, types, borrow checks, and the library, which is written in Pon |
| `crates/pon_ir`, `pon_codegen` | the simple form of a program, and machine code from it in one pass |
| `crates/pon_ssa`, `pon_opt`, `pon_emit` | the optimizer and its code generator, for `--release` |
| `crates/pon_link` | writes executables for macOS, Linux and Windows, and loads code into memory |
| `crates/pon_fuzz` | random programs that are compared with rustc, and speed tests |

## Work on Pon

```sh
./quick.sh                        # a quick sample of the tests, compared with rustc
cargo test --workspace            # everything, which takes long
python3 tools/suites.py 1/4       # one quarter of everything
python3 tools/programs.py PON     # about 1,400 programs with the compiler PON and with rustc
```

Every push runs all of this on GitHub, and random programs too. [programs/known.txt](programs/known.txt) lists the programs that
Pon is known to treat wrongly.

The one rule that decides everything: Pon may refuse a program that Rust accepts, with a clear error, but it must never
run one differently. If you find one, a small example in an issue helps most.

## License

[Apache License 2.0](LICENSE): you may use, change and share Pon, also in products that you sell, as long as the license and
the notices stay with it.

Made with [T3 Code](https://t3.codes).
