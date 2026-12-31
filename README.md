![Tovi — Rust in milliseconds. Pip the swift flies above the benchmark results.](assets/launch.png)

# Tovi

Tovi is an experimental native compiler for a subset of Rust 2024. Write a function, run it,
change a line, and run it again. A background process remembers the last build so you can get
feedback while the edit is still fresh.

[Get started](#start) · [Examples](examples) · [Agent guide](docs/GUIDE.md) · [Compiler design](docs/DESIGN.md) · [Known issues](programs/known.txt)

## Progress so far

| Milestone | What you can try today |
| --- | --- |
| Incremental builds | Edit [the Collatz example](examples/hello.tovi) and run `tovi test examples/hello.tovi` again. |
| Native execution | Run code in memory or write a standalone executable. Tovi has its own code generators, optimizer and linker, with no LLVM dependency. |
| Six targets | Build for macOS, Linux and Windows on both x86-64 and ARM64. [See the build commands](#your-first-program). |
| Machine-readable errors | Use `tovi check --json` to get source ranges and suggested edits for [automated repairs](#errors). |
| Compatibility testing | The [comparison suite](programs) contains over 1,200 Rust source files. We compare results with `rustc` and [generate new cases](crates/tovi_fuzz) to find disagreements. |

> **Experimental.** Tovi can accept invalid Rust or produce an incorrect result. Keep `rustc`
> as the final check. Packages, threads and async Rust are still [outside the supported subset](#what-works).

## Start

You need [Rust](https://rustup.rs) 1.100 or newer to build Tovi itself, and one of these:

- a Mac with an Apple or 64-bit Intel chip and Apple's command line tools (`xcode-select --install`),
- Linux on a 64-bit ARM or Intel/AMD computer, with glibc (Debian, Ubuntu, Fedora, Amazon Linux and others),
- Windows 10 or newer on an Intel/AMD computer, or Windows 11 on an ARM computer, with the C++ build tools that Rust asks for. Use `tovi stop` before
  you replace `tovi.exe`: Windows refuses that while the background process runs.

```sh
git clone https://github.com/Prashants0/tovi
cd tovi
cargo install --path crates/tovi
```

Then run an example:

```sh
tovi run examples/shapes.tovi
```

```text
2 shapes with an area of 7.14
[("be", 2), ("not", 1), ("or", 1), ("to", 2)]
```

## Your first program

Save this as `hello.tovi`:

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
| `tovi check hello.tovi` | reports errors, runs nothing |
| `tovi run hello.tovi` | compiles in memory and runs |
| `tovi run --release hello.tovi` | the same with optimized code |
| `tovi test hello.tovi` | runs the `#[test]` functions, with `--release` optimized |
| `tovi build --release hello.tovi -o hello` | writes a program that runs without Tovi |
| `tovi build --target x86_64-apple-darwin hello.tovi -o hello` | writes a program for an Intel Mac (`aarch64-apple-darwin` for Apple silicon) |
| `tovi build --target aarch64-unknown-linux-gnu hello.tovi -o hello` | writes a program for Linux, on a Mac too (`x86_64-unknown-linux-gnu` for Intel/AMD); `x86_64-pc-windows-msvc` for Windows, `aarch64-pc-windows-msvc` for Windows on ARM |
| `tovi stop` | ends the background process |

The first command starts a small background process that remembers what is compiled already, so only what you
change is compiled again. It ends by itself after 30 idle minutes. `tovi help` shows all options.

## Errors

```text
error[missing-mut]: `total` is changed here, but is not declared `mut`
 --> fix.tovi:3:5
  |
3 |     total += 2;
  |     ^^^^^^^^^^
  = fix: declare it `mut`
         at 2:9 insert `mut `
```

With `--json`, the same error is one line of data. A tool applies the repair by replacing the bytes from `start` to `end`:

```json
{"type":"error","code":"missing-mut","message":"`total` is changed here, but is not declared `mut`","file":"fix.tovi","start":35,"end":45,"line":3,"column":5,"fix":{"description":"declare it `mut`","start":20,"end":20,"replacement":"mut "}}
```

## Use it with an AI agent

Put this into the instructions of your agent (`AGENTS.md`, `CLAUDE.md` or similar), together with
[docs/GUIDE.md](docs/GUIDE.md), which has all of Tovi in one page:

```text
Write programs in Tovi: plain Rust (edition 2024) in a file that ends in .tovi, with modules in files of their own (`mod name;`) if it gets long.
After each change run `tovi check --json FILE.tovi`, apply the `fix` of each error, then run `tovi test FILE.tovi`.
An error with the code `unsupported` means that Rust has it but Tovi does not yet: write it another way.
```

## What works

| Works | Not yet |
|---|---|
| structs, enums, `match`, generics, traits, `dyn`, closures, iterators, `macro_rules!` | procedural macros |
| ownership, borrowing and lifetimes, checked as in Rust | threads, `async`, `unsafe` |
| `Vec`, `String`, `HashMap`, `BTreeMap`, `VecDeque`, `BinaryHeap`, `Rc`, `RefCell` | packages |
| all number types, formatting, `Result` and `?`, constants, modules, also in files of their own | the web |
| files and folders, time, networking (TCP and UDP), other programs, arguments, standard input and output, tests | |

Everything on the right is planned. A few things differ from Rust on purpose, for example that a panic runs no
`drop`. [docs/GUIDE.md](docs/GUIDE.md) lists them, and what to write instead of what is missing.

## Speed

On 28 December 2026, we benchmarked a generated program with 3,000 functions. These are timings for one workload. They do not predict the build time of a Cargo project.

| Operation | Elapsed time |
|---|---:|
| Full build | **6.9 ms** |
| Full build with `--release` | **12.9 ms** |
| Edit to result | **~3.1 ms** |

The [benchmark notes](docs/DESIGN.md) explain the inputs and the differences between the C and Rust comparisons.

The optimized programs were compared on 27 small benchmarks: Tovi's took 0.90 times the processor time of `clang -O2`,
and `rustc -O` took 1.05 times. Not every program wins: the furthest behind needed 1.5 times as long as clang.
How this was measured is in [docs/DESIGN.md](docs/DESIGN.md).

## How it works

```text
hello.tovi → tovi_front → tovi_ir ┬→ tovi_codegen ────────────────────┐
                                  └→ tovi_ssa → tovi_opt → tovi_emit ─┤
                                      (--release)                     ↓
                                                                  tovi_link
                                                                      ↓
                                                              run or save binary
```

| Folder | What is in it |
|---|---|
| `crates/tovi` | the `tovi` command and its background process |
| `crates/tovi_front` | reading, types, borrow checks, and the library, which is written in Tovi |
| `crates/tovi_ir`, `tovi_codegen` | the simple form of a program, and machine code from it in one pass |
| `crates/tovi_ssa`, `tovi_opt`, `tovi_emit` | the optimizer and its code generator, for `--release` |
| `crates/tovi_link` | writes executables for macOS, Linux and Windows, and loads code into memory |
| `crates/tovi_fuzz` | random programs that are compared with rustc, and speed tests |

## Work on Tovi

```sh
./quick.sh                        # a quick sample of the tests, compared with rustc
cargo test --workspace            # everything, which takes long
python3 tools/suites.py 1/4       # one quarter of everything
python3 tools/programs.py target/release/tovi     # compare with rustc
```

The [CI workflow](.github/workflows/check.yml) runs on pushes. The [nightly workflow](.github/workflows/hunt.yml) tests random programs. [programs/known.txt](programs/known.txt) lists the programs that
Tovi is known to treat wrongly.

The one rule that decides everything: Tovi may refuse a program that Rust accepts, with a clear error, but it must never
run one differently. If you find one, a small example in an issue helps most.

## License

[Apache License 2.0](LICENSE): you may use, change and share Tovi, also in products that you sell, as long as the license and
the notices stay with it.

Meet [Pip the swift](docs/LAUNCH.md#pip-the-swift), Tovi’s mascot.

[Launch copy and logo guide](docs/LAUNCH.md) · Made with [T3 Code](https://t3.codes).
