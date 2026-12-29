use std::collections::BTreeSet;
use std::iter::Peekable;
use std::str::Chars;

enum Atom {
    Any,
    Literal(char),
    Class(Vec<(char, char)>),
    Group(Vec<Term>),
}

struct Term {
    atom: Atom,
    quantifier: Option<char>,
}

fn parse(input: &mut Peekable<Chars<'_>>) -> Vec<Term> {
    let mut terms = Vec::new();
    while let Some(c) = input.next_if(|&c| c != ')') {
        let atom = match c {
            '.' => Atom::Any,
            '(' => {
                let group = parse(input);
                assert_eq!(input.next(), Some(')'));
                Atom::Group(group)
            }
            '[' => {
                let mut ranges = Vec::new();
                while let Some(start) = input.next_if(|&c| c != ']') {
                    let end = if input.next_if_eq(&'-').is_some() {
                        input.next().expect("range end")
                    } else {
                        start
                    };
                    ranges.push((start, end));
                }
                assert_eq!(input.next(), Some(']'));
                Atom::Class(ranges)
            }
            _ => Atom::Literal(c),
        };
        let quantifier = input.next_if(|c| "*+?".contains(*c));
        terms.push(Term { atom, quantifier });
    }
    terms
}

type Positions = BTreeSet<usize>;

impl Atom {
    fn advance(&self, text: &[char], starts: Positions) -> Positions {
        if let Self::Group(terms) = self {
            return evaluate(terms, text, starts);
        }
        starts
            .into_iter()
            .filter_map(|i| {
                let &c = text.get(i)?;
                let matches = match self {
                    Self::Any => true,
                    Self::Literal(ch) => c == *ch,
                    Self::Class(ranges) => ranges.iter().any(|&(a, b)| a <= c && c <= b),
                    Self::Group(_) => unreachable!(),
                };
                matches.then_some(i + 1)
            })
            .collect()
    }
}

// Keep all possible end positions, including shorter matches needed by later terms.
fn evaluate(terms: &[Term], text: &[char], mut positions: Positions) -> Positions {
    for term in terms {
        let mut ends = if matches!(term.quantifier, Some('*' | '?')) {
            positions.clone()
        } else {
            Positions::new()
        };
        let mut frontier = positions;
        while !frontier.is_empty() {
            frontier = term.atom.advance(text, frontier);
            frontier.retain(|i| ends.insert(*i));
            if !matches!(term.quantifier, Some('*' | '+')) {
                break;
            }
        }
        positions = ends;
    }
    positions
}

fn main() {
    for (pattern, cases) in [
        ("(ab)+c?", [("ab", true), ("ababc", true), ("c", false)]),
        ("[a-z]+[0-9]?", [("z9", true), ("cat", true), ("A", false)]),
        ("a.*b", [("ab", true), ("aλbb", true), ("ba", false)]),
        ("([xy]?)*z", [("z", true), ("xyxz", true), ("xzq", false)]),
        (
            "(ha(ha)?)+!",
            [("haha!", true), ("ha!", true), ("!", false)],
        ),
    ] {
        let mut input = pattern.chars().peekable();
        let terms = parse(&mut input);
        assert!(input.next().is_none());
        for (sample, expected) in cases {
            let text: Vec<_> = sample.chars().collect();
            let matched = evaluate(&terms, &text, Positions::from([0])).contains(&text.len());
            println!("{pattern:16} {sample:8} {matched}");
            assert_eq!(matched, expected);
        }
    }
}
