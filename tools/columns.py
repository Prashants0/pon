"""Regenerate the panic location width ranges with the rustc used in CI."""
import itertools
from pathlib import Path
import subprocess
import tempfile

# Unlike column!(), Location::caller() reports display columns. Measure one
# scalar in a comment per line against a line containing no scalar.
def widths(folder):
    path = folder / "columns.rs"
    exe = folder / "columns"
    for start in range(0, 0x110000, 16384):
        rows = []
        for n in range(start, start + 16384):
            c = ' ' if 0xd800 <= n <= 0xdfff or n in (10, 13) else chr(n)
            rows.append(f"/* {c} */col(),")
        path.write_text("""
#[track_caller] const fn col() -> u32 { std::panic::Location::caller().column() }
fn main() {
    let widths = [
""" + "\n".join(rows) + """
    ];
    for n in widths { println!("{}", n - 7); }
}
""", encoding="utf-8")
        subprocess.run(["rustc", "--edition=2024", "--cap-lints=allow", "-o", exe, path], check=True)
        yield from map(int, subprocess.check_output([exe]).splitlines())


with tempfile.TemporaryDirectory() as tmp:
    at = 0
    bounds = {0: [], 2: [], 3: [], 4: []}
    for width, group in itertools.groupby(widths(Path(tmp))):
        end = at + sum(1 for _ in group)
        if width != 1:
            bounds[width].extend([at, end])
        at = end
    assert at == 0x110000
    for width, name in [(0, "ZERO"), (2, "WIDE"), (3, "THREE"), (4, "FOUR")]:
        print(f"const {name}: &[u32] = &[")
        for i in range(0, len(bounds[width]), 12):
            row = bounds[width][i:i + 12]
            print("    " + ", ".join(map(hex, row)) + ",")
        print("];")
