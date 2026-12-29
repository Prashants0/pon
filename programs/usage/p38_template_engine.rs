use std::collections::HashMap;

#[derive(Debug, Clone)]
enum CtxVal {
    Text(String),
    Bool(bool),
    List(Vec<HashMap<String, CtxVal>>),
}

#[derive(Debug)]
enum Node {
    Literal(String),
    Var(String),
    If { key: String, body: Vec<Node> },
    Each { key: String, body: Vec<Node> },
}

fn parse_nodes<'a>(mut src: &'a str, stop_tag: Option<&str>) -> Result<(Vec<Node>, &'a str), String> {
    let mut nodes = Vec::new();
    while !src.is_empty() {
        let Some(open) = src.find("{{") else {
            nodes.push(Node::Literal(src.to_string()));
            return Ok((nodes, ""));
        };
        if open > 0 {
            nodes.push(Node::Literal(src[..open].to_string()));
        }
        let after_open = &src[open + 2..];
        let close = after_open.find("}}").ok_or("unclosed tag")?;
        let tag = after_open[..close].trim();
        src = &after_open[close + 2..];

        if let Some(stop) = stop_tag
            && tag == stop
        {
            return Ok((nodes, src));
        }

        if let Some(key) = tag.strip_prefix("#if ") {
            let (body, rest) = parse_nodes(src, Some("/if"))?;
            nodes.push(Node::If { key: key.trim().to_string(), body });
            src = rest;
        } else if let Some(key) = tag.strip_prefix("#each ") {
            let (body, rest) = parse_nodes(src, Some("/each"))?;
            nodes.push(Node::Each { key: key.trim().to_string(), body });
            src = rest;
        } else {
            nodes.push(Node::Var(tag.to_string()));
        }
    }
    if let Some(stop) = stop_tag {
        return Err(format!("missing {{{{{stop}}}}}"));
    }
    Ok((nodes, ""))
}

fn render_nodes(nodes: &[Node], ctx: &HashMap<String, CtxVal>, out: &mut String) {
    for node in nodes {
        match node {
            Node::Literal(s) => out.push_str(s),
            Node::Var(k) => {
                if let Some(val) = ctx.get(k) {
                    match val {
                        CtxVal::Text(s) => out.push_str(s),
                        CtxVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
                        CtxVal::List(l) => out.push_str(&format!("[{} items]", l.len())),
                    }
                }
            }
            Node::If { key, body } => {
                let truthy = match ctx.get(key) {
                    Some(CtxVal::Bool(b)) => *b,
                    Some(CtxVal::Text(s)) => !s.is_empty(),
                    Some(CtxVal::List(l)) => !l.is_empty(),
                    None => false,
                };
                if truthy {
                    render_nodes(body, ctx, out);
                }
            }
            Node::Each { key, body } => {
                if let Some(CtxVal::List(items)) = ctx.get(key) {
                    for item in items {
                        let mut merged = ctx.clone();
                        for (ik, iv) in item {
                            merged.insert(ik.clone(), iv.clone());
                        }
                        render_nodes(body, &merged, out);
                    }
                }
            }
        }
    }
}

fn main() {
    let tpl = "Report for {{user}}:\n{{#if premium}}[PRO]\n{{/if}}{{#each orders}}- {{sku}} x{{qty}}\n{{/each}}Done.";
    let (ast, _) = parse_nodes(tpl, None).expect("parse ok");

    let mut ctx = HashMap::new();
    ctx.insert("user".into(), CtxVal::Text("Ada".into()));
    ctx.insert("premium".into(), CtxVal::Bool(true));

    let mut o1 = HashMap::new();
    o1.insert("sku".into(), CtxVal::Text("WIDGET".into()));
    o1.insert("qty".into(), CtxVal::Text("3".into()));
    let mut o2 = HashMap::new();
    o2.insert("sku".into(), CtxVal::Text("GADGET".into()));
    o2.insert("qty".into(), CtxVal::Text("1".into()));
    ctx.insert("orders".into(), CtxVal::List(vec![o1, o2]));

    let mut out = String::new();
    render_nodes(&ast, &ctx, &mut out);
    println!("{out}");
}
