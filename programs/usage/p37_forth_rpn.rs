use std::collections::HashMap;

struct Forth {
    stack: Vec<i64>,
    dict: HashMap<String, Vec<String>>,
    output: Vec<String>,
}

impl Forth {
    fn new() -> Self {
        Self {
            stack: Vec::new(),
            dict: HashMap::new(),
            output: Vec::new(),
        }
    }

    fn pop(&mut self) -> Result<i64, String> {
        self.stack.pop().ok_or_else(|| "stack underflow".to_string())
    }

    fn eval_tokens(&mut self, tokens: &[String]) -> Result<(), String> {
        let mut i = 0;
        while i < tokens.len() {
            let tok = tokens[i].as_str();
            if tok == ":" {
                i += 1;
                let name = tokens.get(i).ok_or("missing word name")?.to_ascii_lowercase();
                i += 1;
                let mut body = Vec::new();
                while i < tokens.len() && tokens[i] != ";" {
                    body.push(tokens[i].clone());
                    i += 1;
                }
                if i >= tokens.len() {
                    return Err("unterminated word definition".to_string());
                }
                self.dict.insert(name, body);
                i += 1;
                continue;
            }
            if tok == "if" {
                let cond = self.pop()?;
                let mut then_branch = Vec::new();
                let mut else_branch = Vec::new();
                let mut in_else = false;
                let mut depth = 1;
                i += 1;
                while i < tokens.len() && depth > 0 {
                    let t = tokens[i].as_str();
                    if t == "if" {
                        depth += 1;
                    } else if t == "then" {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if t == "else" && depth == 1 {
                        in_else = true;
                        i += 1;
                        continue;
                    }
                    if in_else {
                        else_branch.push(tokens[i].clone());
                    } else {
                        then_branch.push(tokens[i].clone());
                    }
                    i += 1;
                }
                if cond != 0 {
                    self.eval_tokens(&then_branch)?;
                } else {
                    self.eval_tokens(&else_branch)?;
                }
                i += 1;
                continue;
            }

            let lower = tok.to_ascii_lowercase();
            if let Some(body) = self.dict.get(&lower).cloned() {
                self.eval_tokens(&body)?;
            } else if let Ok(n) = tok.parse::<i64>() {
                self.stack.push(n);
            } else {
                match lower.as_str() {
                    "+" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(a + b); }
                    "-" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(a - b); }
                    "*" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(a * b); }
                    "/" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(a / b); }
                    "mod" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(a % b); }
                    "dup" => { let a = *self.stack.last().ok_or("underflow")?; self.stack.push(a); }
                    "drop" => { self.pop()?; }
                    "swap" => {
                        let b = self.pop()?;
                        let a = self.pop()?;
                        self.stack.push(b);
                        self.stack.push(a);
                    }
                    "over" => {
                        if self.stack.len() < 2 { return Err("underflow".into()); }
                        let v = self.stack[self.stack.len() - 2];
                        self.stack.push(v);
                    }
                    "<" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(i64::from(a < b)); }
                    "=" => { let b = self.pop()?; let a = self.pop()?; self.stack.push(i64::from(a == b)); }
                    "." => { let a = self.pop()?; self.output.push(a.to_string()); }
                    _ => return Err(format!("unknown word: {tok}")),
                }
            }
            i += 1;
        }
        Ok(())
    }

    fn eval(&mut self, src: &str) -> Result<(), String> {
        let toks: Vec<String> = src.split_whitespace().map(String::from).collect();
        self.eval_tokens(&toks)
    }
}

fn main() {
    let mut f = Forth::new();
    let script = "\
        : square dup * ;
        : cube dup square * ;
        : abs dup 0 < if 0 swap - then ;
        : gcd dup 0 = if drop else swap over mod gcd then ;
        5 square .
        3 cube .
        -42 abs .
        48 18 gcd .
        10 20 30 + + .";
    f.eval(script).expect("forth ok");
    println!("output: {}", f.output.join(" "));
    println!("stack: {:?}", f.stack);
}
