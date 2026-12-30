// Lengths in types that come from values of types which lead back to these: they are made while the types are being declared.
#[derive(Debug, Clone, Copy, PartialEq)] enum Small { A(u16, bool), B(char), C }
#[derive(Debug, Clone, Copy, PartialEq)] enum Node { Leaf(bool), Pair(&'static Node, Option<&'static Tree>), Many(&'static [Option<Tree>]), Room([u8; EIGHT]) }
#[derive(Debug, Clone, Copy, PartialEq)] enum Tree { Empty, One(&'static [Node], bool), Text(&'static str), Few([Option<Small>; EIGHT]) }
#[derive(Debug, Clone, Copy, PartialEq)] struct Leaf { of: Option<&'static Wide>, b: Option<bool> }
#[derive(Debug, Clone, Copy, PartialEq)] enum Wide { X([Option<Leaf>; FOUR]), Y(Result<Leaf, u8>), Z }
#[derive(Debug, Clone, Copy, PartialEq)] struct More { a: Option<Option<bool>>, of: &'static [Wide], n: [Option<Option<bool>>; FOUR] }
#[derive(Debug, Clone, Copy, PartialEq)] struct Wrap<T> { a: Option<T>, more: &'static [More], n: [Option<T>; FOUR] }
const fn small(s: Option<Small>) -> usize { match s { Some(Small::A(n, b)) => n as usize + b as usize, Some(Small::B(_)) => 4, Some(Small::C) => 1, None => 8 } }
const EIGHT: usize = small(None) + small([None, Some(Small::C)][1]) - 1;
const FOUR: usize = small(Some(Small::B('a')));
const TREES: [Option<Tree>; 4] = [None, Some(Tree::Empty), Some(Tree::One(&[Node::Leaf(true), Node::Many(&[None, Some(Tree::Text("in"))]), Node::Room([7; EIGHT])], true)), Some(Tree::Few([Some(Small::B('\u{10ffff}')), None, Some(Small::C), Some(Small::A(9, false)), None, None, None, None]))];
static WIDE: [Wide; 3] = [Wide::X([None, Some(Leaf { of: Some(&Wide::Z), b: None }), None, Some(Leaf { of: None, b: Some(false) })]), Wide::Y(Err(3)), Wide::Y(Ok(Leaf { of: Some(&Wide::Y(Err(1))), b: Some(true) }))];
const WRAP: Wrap<Wrap<Tree>> = Wrap { a: Some(Wrap { a: None, more: &[], n: TREES }), more: &[More { a: Some(None), of: &[], n: [Some(Some(true)), None, Some(None), Some(Some(false))] }], n: [None; FOUR] };
#[inline(never)] fn change(all: &mut [Option<Tree>], w: &mut Wrap<Wrap<Tree>>, n: usize) -> Option<Tree> {
    let old = all[n % 4]; all[n % 4] = w.a.and_then(|a| a.n[(n + 1) % 4]); w.n[n % 4] = w.a; if let Some(a) = &mut w.a { a.n[n % 4] = old; if n % 3 == 0 { a.a = Some(Tree::One(&[Node::Pair(&Node::Leaf(false), None)], n % 2 == 0)) } } old
}
fn main() {
    println!("{TREES:?}\n{WIDE:?}\n{WRAP:?}");
    let (mut all, mut w) = (TREES, WRAP);
    for n in 0..9 { let o = change(&mut all, &mut w, n); println!("{o:?} {:?} {}", all[n % 4], w.n.iter().filter(|x| x.is_some()).count()) }
    println!("{all:?} {w:?} {}", w == WRAP);
}
