//! Builders made by a macro, with defaults and required fields.
use std::fmt;
use std::time::Duration;

macro_rules! builder {
    (
        $(#[$m:meta])*
        $vis:vis struct $name:ident => $builder:ident {
            required { $($rvis:vis $req:ident : $rty:ty),* $(,)? }
            optional { $($ovis:vis $opt:ident : $oty:ty = $default:expr),* $(,)? }
        }
    ) => {
        $(#[$m])*
        $vis struct $name {
            $($rvis $req: $rty,)*
            $($ovis $opt: $oty,)*
        }

        #[derive(Default)]
        $vis struct $builder {
            $($req: Option<$rty>,)*
            $($opt: Option<$oty>,)*
        }

        impl $name {
            $vis fn builder() -> $builder {
                $builder::default()
            }
        }

        impl $builder {
            $(
                $vis fn $req(mut self, value: impl Into<$rty>) -> Self {
                    self.$req = Some(value.into());
                    self
                }
            )*
            $(
                $vis fn $opt(mut self, value: impl Into<$oty>) -> Self {
                    self.$opt = Some(value.into());
                    self
                }
            )*
            $vis fn build(self) -> Result<$name, Missing> {
                Ok($name {
                    $($req: self.$req.ok_or(Missing { of: stringify!($name), field: stringify!($req) })?,)*
                    $($opt: self.$opt.unwrap_or_else(|| $default),)*
                })
            }
        }
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    of: &'static str,
    field: &'static str,
}
impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: `{}` was not given", self.of, self.field)
    }
}

builder! {
    /// What is asked of a server.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Request => RequestBuilder {
        required {
            pub url: String,
            pub method: Method,
        }
        optional {
            pub timeout: Duration = Duration::from_secs(30),
            headers: Vec<(String, String)> = vec![("accept".to_string(), "*/*".to_string())],
            pub retries: u32 = if cfg!(debug_assertions) { 1 } else { 1 },
            body: Option<String> = None,
        }
    }
}

builder! {
    #[derive(Debug)]
    struct Point => PointBuilder { required { x: i64, y: i64 } optional {} }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method { Get, Post }

impl From<&str> for Method {
    fn from(s: &str) -> Self {
        if s.eq_ignore_ascii_case("post") { Method::Post } else { Method::Get }
    }
}

impl Request {
    fn show(&self) -> String {
        let mut s = format!("{:?} {} ({:?}, {} tries)", self.method, self.url, self.timeout, self.retries + 1);
        for (k, v) in &self.headers {
            s += &format!("\n  {k}: {v}");
        }
        if let Some(b) = &self.body {
            s.push_str("\n\n  ");
            s.push_str(b);
        }
        s
    }
}

fn main() {
    let r = Request::builder().url("http://a.example/").method("get").build().unwrap();
    println!("{}", r.show());
    let r = Request::builder()
        .method(Method::Post)
        .url(String::from("http://b.example/x"))
        .timeout(Duration::from_millis(1500))
        .headers([("a", "1"), ("b", "2")].map(|(k, v)| (k.to_string(), v.to_string())))
        .body("hello".to_string())
        .build()
        .unwrap();
    println!("{}", r.show());
    println!("{}", Request::builder().method("post").build().unwrap_err());
    match Point::builder().x(3).build() {
        Ok(p) => println!("{p:?}"),
        Err(e) => println!("{e}"),
    }
    let p = Point::builder().y(4).x(3i32).build().expect("both are there");
    println!("{p:?} {}", p.x * p.y);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults() {
        let r = Request::builder().url("u").method("GET").build().unwrap();
        assert_eq!(r.timeout, Duration::from_secs(30));
        assert_eq!(r.headers.len(), 1);
        assert_eq!(r, r.clone());
    }
    #[test]
    #[should_panic]
    fn nothing_given() {
        Request::builder().build().unwrap();
    }
}
