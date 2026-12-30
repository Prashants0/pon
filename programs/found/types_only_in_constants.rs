// Types that are only in the value of a constant or static, in every form that a constant takes on its way into a program.
#[derive(Debug, Clone, Copy, PartialEq)] enum Node { Leaf(bool), Many(&'static [Option<Tree>]), Named { at: u16, on: Option<bool> } }
#[derive(Debug, Clone, Copy, PartialEq)] enum Tree { Empty, One(&'static [Node], bool), Two(&'static (Node, Pair)) }
#[derive(Debug, Clone, Copy, PartialEq)] struct Pair { a: Option<&'static Far>, b: Result<bool, u8> }
#[derive(Debug, Clone, Copy, PartialEq)] enum Far { A(char), B { of: &'static [Near; 2] }, C }
#[derive(Debug, Clone, Copy, PartialEq)] enum Near { X(Option<char>), Y(&'static str) }
const TREES: [Option<Tree>; 3] = [None, Some(Tree::Empty), Some(Tree::One(&[Node::Leaf(true), Node::Many(&[None, Some(Tree::Two(&(Node::Leaf(false), Pair { a: Some(&Far::B { of: &[Near::X(None), Near::Y("y")] }), b: Err(7) })))]), Node::Named { at: 9, on: Some(false) }], true))];
static DEEP: &[Tree] = &[Tree::Two(&(Node::Named { at: 1, on: None }, Pair { a: Some(&Far::A('q')), b: Ok(true) })), Tree::One(&[], false)];
struct Has; impl Has { const T: Tree = Tree::Two(&(Node::Many(&[]), Pair { a: None, b: Ok(false) })); }
fn pick(n: usize) -> Option<Tree> { TREES[n] }
fn count(t: &Tree) -> usize { match t { Tree::Empty => 1, Tree::One(v, b) => v.len() * 10 + *b as usize, Tree::Two(p) => 100 + p.1.b.is_ok() as usize } }
fn main() {
    for n in 0..3 { println!("{:?} {}", pick(n), pick(n).map_or(0, |t| count(&t))) }
    println!("{DEEP:?} {:?} {}", Has::T, TREES[2] == Some(Has::T));
    if let Some(Tree::One([_, Node::Many([_, Some(Tree::Two((_, p)))]), ..], _)) = pick(2) { if let Some(Far::B { of }) = p.a { println!("{:?} {:?}", of[0], of[1]) } }
}
