// A table drawn in text from rows of any type: a trait says how a value becomes a cell and how it is lined up.
use std::fmt::{self, Display};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Align {
    Left,
    Right,
    Center,
}

trait Cell {
    fn text(&self) -> String;
    fn align(&self) -> Align {
        Align::Left
    }
}

impl Cell for str {
    fn text(&self) -> String {
        self.to_string()
    }
}
impl Cell for String {
    fn text(&self) -> String {
        self.clone()
    }
}
macro_rules! number_cells {
    ($($t:ty),*) => {$(
        impl Cell for $t {
            fn text(&self) -> String { self.to_string() }
            fn align(&self) -> Align { Align::Right }
        }
    )*};
}
number_cells!(i32, i64, u32, u64, usize);
impl Cell for f64 {
    fn text(&self) -> String {
        format!("{self:.2}")
    }
    fn align(&self) -> Align {
        Align::Right
    }
}
impl Cell for bool {
    fn text(&self) -> String {
        if *self { "yes" } else { "no" }.to_string()
    }
    fn align(&self) -> Align {
        Align::Center
    }
}
impl<T: Cell> Cell for Option<T> {
    fn text(&self) -> String {
        self.as_ref().map_or_else(|| "-".to_string(), Cell::text)
    }
    fn align(&self) -> Align {
        self.as_ref().map_or(Align::Center, Cell::align)
    }
}
impl<T: Cell + ?Sized> Cell for &T {
    fn text(&self) -> String {
        (**self).text()
    }
    fn align(&self) -> Align {
        (**self).align()
    }
}

struct Money(i64);
impl Cell for Money {
    fn text(&self) -> String {
        let sign = if self.0 < 0 { "-" } else { "" };
        format!("{sign}{}.{:02} €", self.0.abs() / 100, self.0.abs() % 100)
    }
    fn align(&self) -> Align {
        Align::Right
    }
}

struct Column<'a, R> {
    title: &'a str,
    cell: Box<dyn Fn(&R) -> Box<dyn Cell + 'a> + 'a>,
}

struct Table<'a, R> {
    columns: Vec<Column<'a, R>>,
    rows: Vec<R>,
    footer: Option<Vec<String>>,
}

impl<'a, R> Table<'a, R> {
    fn new() -> Self {
        Table { columns: Vec::new(), rows: Vec::new(), footer: None }
    }
    fn column<C: Cell + 'a>(mut self, title: &'a str, get: impl Fn(&R) -> C + 'a) -> Self {
        self.columns.push(Column { title, cell: Box::new(move |row| Box::new(get(row))) });
        self
    }
    fn rows(mut self, rows: impl IntoIterator<Item = R>) -> Self {
        self.rows.extend(rows);
        self
    }
    fn footer<const N: usize>(mut self, cells: [&dyn Cell; N]) -> Self {
        self.footer = Some(cells.iter().map(|c| c.text()).collect());
        self
    }
    fn sorted_by<K: Ord>(mut self, key: impl Fn(&R) -> K) -> Self {
        self.rows.sort_by_key(key);
        self
    }
}

fn width(text: &str) -> usize {
    text.chars().count()
}

fn padded(text: &str, to: usize, align: Align) -> String {
    let space = to.saturating_sub(width(text));
    let (left, right) = match align {
        Align::Left => (0, space),
        Align::Right => (space, 0),
        Align::Center => (space / 2, space - space / 2),
    };
    format!("{}{text}{}", " ".repeat(left), " ".repeat(right))
}

impl<R> Display for Table<'_, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cells: Vec<Vec<(String, Align)>> = self.rows.iter().map(|row| self.columns.iter().map(|c| {
            let cell = (c.cell)(row);
            (cell.text(), cell.align())
        }).collect()).collect();
        let widths: Vec<usize> = self.columns.iter().enumerate().map(|(i, c)| {
            let body = cells.iter().map(|r| width(&r[i].0)).max().unwrap_or(0);
            let foot = self.footer.as_ref().and_then(|ft| ft.get(i)).map_or(0, |t| width(t));
            width(c.title).max(body).max(foot)
        }).collect();
        let rule = |f: &mut fmt::Formatter<'_>, (l, m, r): (char, char, char)| {
            let line: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
            writeln!(f, "{l}{}{r}", line.join(&m.to_string()))
        };
        rule(f, ('┌', '┬', '┐'))?;
        let titles: Vec<String> = self.columns.iter().zip(&widths).map(|(c, &w)| padded(c.title, w, Align::Center)).collect();
        writeln!(f, "│ {} │", titles.join(" │ "))?;
        rule(f, ('├', '┼', '┤'))?;
        for row in &cells {
            let line: Vec<String> = row.iter().zip(&widths).map(|((t, a), &w)| padded(t, w, *a)).collect();
            writeln!(f, "│ {} │", line.join(" │ "))?;
        }
        if let Some(footer) = &self.footer {
            rule(f, ('├', '┼', '┤'))?;
            let line: Vec<String> = widths.iter().enumerate().map(|(i, &w)| padded(footer.get(i).map_or("", |s| s), w, Align::Right)).collect();
            writeln!(f, "│ {} │", line.join(" │ "))?;
        }
        rule(f, ('└', '┴', '┘'))
    }
}

struct Employee {
    name: String,
    team: &'static str,
    salary: i64,
    remote: bool,
    rating: Option<f64>,
}

fn main() {
    let staff = vec![
        Employee { name: "Zoë Åkesson".into(), team: "compiler", salary: 7_250_000, remote: true, rating: Some(4.5) },
        Employee { name: "Bo".into(), team: "runtime", salary: 6_100_050, remote: false, rating: None },
        Employee { name: "Chidi Okonkwo-Bell".into(), team: "compiler", salary: 8_000_000, remote: true, rating: Some(3.875) },
        Employee { name: "Dana".into(), team: "docs", salary: -5, remote: false, rating: Some(5.0) },
    ];
    let total: i64 = staff.iter().map(|e| e.salary).sum();
    let count = staff.len();
    let suffix = String::from(" team");
    let table = Table::new()
        .column("#", |e: &Employee| e.name.len())
        .column("Name", |e: &Employee| e.name.clone())
        .column("Team", |e: &Employee| format!("{}{suffix}", e.team))
        .column("Salary", |e: &Employee| Money(e.salary))
        .column("Remote", |e: &Employee| e.remote)
        .column("Rating", |e: &Employee| e.rating)
        .rows(staff)
        .sorted_by(|e| std::cmp::Reverse(e.salary))
        .footer([&count, &"all", &"", &Money(total)]);
    print!("{table}");

    let squares = Table::new()
        .column("n", |n: &i32| *n)
        .column("n²", |n: &i32| n * n)
        .column("√n", |n: &i32| (*n as f64).sqrt())
        .column("even", |n: &i32| n % 2 == 0)
        .column("half", |n: &i32| if n % 2 == 0 { Some(n / 2) } else { None })
        .rows([1, 4, 9, 10, 144]);
    print!("{squares}");
    let empty: Table<(&str, u64)> = Table::new().column("key", |r: &(&str, u64)| r.0).column("value", |r: &(&str, u64)| r.1);
    print!("{empty}");
    println!("{}|{}|{}|", padded("ab", 7, Align::Center), padded("ünï", 2, Align::Left), padded("x", 4, Align::Right));
}
