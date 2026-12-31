/// One option: a switch, or one that takes a value.
#[derive(Debug, Clone)]
pub struct Spec {
    pub(super) long: &'static str,
    pub(super) short: char,
    pub(super) value_name: Option<&'static str>,
    pub(super) help: &'static str,
    pub(super) default: Option<&'static str>,
    pub(super) repeat: bool,
}

impl Spec {
    pub fn switch(long: &'static str, short: char, help: &'static str) -> Self {
        Spec { long, short, value_name: None, help, default: None, repeat: false }
    }
    pub fn value(long: &'static str, short: char, value_name: &'static str, help: &'static str) -> Self {
        Spec { value_name: Some(value_name), ..Spec::switch(long, short, help) }
    }
    pub fn default(self, default: &'static str) -> Self {
        Spec { default: Some(default), ..self }
    }
    pub fn many(mut self) -> Self {
        self.repeat = true;
        self
    }
    pub(super) fn takes_value(&self) -> bool {
        self.value_name.is_some()
    }
    pub(super) fn usage(&self) -> String {
        match self.value_name {
            Some(v) => format!("-{}, --{} <{v}>", self.short, self.long),
            None => format!("-{}, --{}", self.short, self.long),
        }
    }
}
