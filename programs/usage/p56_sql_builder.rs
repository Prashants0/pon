#[derive(Debug, Clone)]
enum SqlVal {
    Int(i64),
    Text(String),
    Bool(bool),
}

impl SqlVal {
    fn render(&self) -> String {
        match self {
            SqlVal::Int(n) => n.to_string(),
            SqlVal::Bool(b) => if *b { "TRUE".into() } else { "FALSE".into() },
            SqlVal::Text(s) => format!("'{}'", s.replace('\'', "''")),
        }
    }
}

struct SelectBuilder {
    table: String,
    columns: Vec<String>,
    joins: Vec<String>,
    wheres: Vec<(String, SqlVal)>,
    group_by: Vec<String>,
    order_by: Vec<(String, bool)>, // (col, asc)
    limit: Option<usize>,
    offset: Option<usize>,
}

impl SelectBuilder {
    fn from(table: &str) -> Self {
        Self {
            table: table.to_string(),
            columns: Vec::new(),
            joins: Vec::new(),
            wheres: Vec::new(),
            group_by: Vec::new(),
            order_by: Vec::new(),
            limit: None,
            offset: None,
        }
    }

    fn select(mut self, cols: &[&str]) -> Self {
        self.columns.extend(cols.iter().map(|s| s.to_string()));
        self
    }

    fn inner_join(mut self, table: &str, on: &str) -> Self {
        self.joins.push(format!("INNER JOIN {table} ON {on}"));
        self
    }

    fn where_eq(mut self, col: &str, val: SqlVal) -> Self {
        self.wheres.push((format!("{col} = ?"), val));
        self
    }

    fn where_gt(mut self, col: &str, val: SqlVal) -> Self {
        self.wheres.push((format!("{col} > ?"), val));
        self
    }

    fn group_by(mut self, col: &str) -> Self {
        self.group_by.push(col.to_string());
        self
    }

    fn order_by(mut self, col: &str, asc: bool) -> Self {
        self.order_by.push((col.to_string(), asc));
        self
    }

    fn limit(mut self, n: usize) -> Self {
        self.limit = Some(n);
        self
    }

    fn offset(mut self, n: usize) -> Self {
        self.offset = Some(n);
        self
    }

    fn build(&self) -> (String, Vec<SqlVal>) {
        let cols = if self.columns.is_empty() {
            "*".to_string()
        } else {
            self.columns.join(", ")
        };
        let mut sql = format!("SELECT {cols} FROM {}", self.table);
        for j in &self.joins {
            sql.push(' ');
            sql.push_str(j);
        }
        let mut params = Vec::new();
        if !self.wheres.is_empty() {
            sql.push_str(" WHERE ");
            let conds: Vec<String> = self
                .wheres
                .iter()
                .enumerate()
                .map(|(i, (expr, v))| {
                    params.push(v.clone());
                    expr.replace('?', &format!("${}", i + 1))
                })
                .collect();
            sql.push_str(&conds.join(" AND "));
        }
        if !self.group_by.is_empty() {
            sql.push_str(" GROUP BY ");
            sql.push_str(&self.group_by.join(", "));
        }
        if !self.order_by.is_empty() {
            sql.push_str(" ORDER BY ");
            let parts: Vec<String> = self
                .order_by
                .iter()
                .map(|(c, asc)| format!("{c} {}", if *asc { "ASC" } else { "DESC" }))
                .collect();
            sql.push_str(&parts.join(", "));
        }
        if let Some(lim) = self.limit {
            sql.push_str(&format!(" LIMIT {lim}"));
        }
        if let Some(off) = self.offset {
            sql.push_str(&format!(" OFFSET {off}"));
        }
        (sql, params)
    }
}

fn main() {
    let (sql, params) = SelectBuilder::from("orders o")
        .select(&["u.name", "COUNT(*) AS cnt", "SUM(o.total) AS rev"])
        .inner_join("users u", "u.id = o.user_id")
        .where_eq("o.status", SqlVal::Text("paid".into()))
        .where_gt("o.total", SqlVal::Int(100))
        .where_eq("u.active", SqlVal::Bool(true))
        .group_by("u.name")
        .order_by("rev", false)
        .order_by("u.name", true)
        .limit(10)
        .offset(20)
        .build();

    println!("SQL: {sql}");
    let rendered: Vec<String> = params.iter().map(SqlVal::render).collect();
    println!("PARAMS: [{}]", rendered.join(", "));
}
