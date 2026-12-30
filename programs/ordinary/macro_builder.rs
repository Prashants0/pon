//! Builders: a struct with defaults, a method for each field, and a check of what must be given.
use std::collections::BTreeMap;

macro_rules! builder {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident via $builder:ident {
            required { $($req:ident: $req_ty:ty),* $(,)? }
            optional { $($opt:ident: $opt_ty:ty = $default:expr),* $(,)? }
        }
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $($req: $req_ty,)*
            $($opt: $opt_ty,)*
        }

        #[derive(Default)]
        $vis struct $builder {
            $($req: Option<$req_ty>,)*
            $($opt: Option<$opt_ty>,)*
        }

        impl $name {
            $vis fn builder() -> $builder {
                $builder::default()
            }
        }

        impl $builder {
            $(
                $vis fn $req(mut self, $req: impl Into<$req_ty>) -> Self {
                    self.$req = Some($req.into());
                    self
                }
            )*
            $(
                $vis fn $opt(mut self, value: $opt_ty) -> Self {
                    self.$opt = Some(value);
                    self
                }
            )*
            $vis fn build(self) -> Result<$name, Vec<&'static str>> {
                let mut missing = Vec::new();
                $(
                    if self.$req.is_none() {
                        missing.push(stringify!($req));
                    }
                )*
                if !missing.is_empty() {
                    return Err(missing);
                }
                Ok($name {
                    $($req: self.$req.unwrap(),)*
                    $($opt: self.$opt.unwrap_or_else(|| $default),)*
                })
            }
        }
    };
}

builder! {
    /// What is sent to a server.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Request via RequestBuilder {
        required { url: String, method: String }
        optional {
            retries: u32 = 3,
            headers: BTreeMap<String, String> = BTreeMap::new(),
            body: Vec<u8> = Vec::new(),
        }
    }
}

builder! {
    #[derive(Debug)]
    struct Window via WindowBuilder {
        required { title: String }
        optional { size: (u32, u32) = (640, 480), visible: bool = true, scale: f32 = 1.5 }
    }
}

fn main() {
    let request = Request::builder()
        .url("http://localhost/items")
        .method("POST")
        .body(b"{}".to_vec())
        .headers(BTreeMap::from([("accept".to_string(), "text/plain".to_string())]))
        .build();
    println!("{request:?}");
    match Request::builder().retries(1).build() {
        Ok(r) => println!("{r:?}"),
        Err(missing) => println!("missing: {}", missing.join(", ")),
    }
    let plain = Request::builder().url("a").method(String::from("GET")).build().unwrap();
    println!("{} {} {} {}", plain.url, plain.method, plain.retries, plain.headers.len() + plain.body.len());

    let window = Window::builder().title("Main").visible(false).build().unwrap();
    let (w, h) = window.size;
    println!("{window:?} {} {}", window.visible, (w * h) as f32 * window.scale);
    println!("{:?}", Window::builder().size((1, 1)).build().map(|w| w.title));
}
