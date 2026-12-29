//! Chess: board representation, legal move generation, perft and a small alpha-beta search.

use std::fmt;
use std::ops::{Index, IndexMut, Not};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Color {
    White,
    Black,
}

impl Not for Color {
    type Output = Color;

    fn not(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]

enum Kind {
    Pawn = 0,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

const PROMOTIONS: [Kind; 4] = [Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight];

impl Kind {
    fn value(self) -> i32 {
        match self {
            Kind::Pawn => 100,
            Kind::Knight => 320,
            Kind::Bishop => 330,
            Kind::Rook => 500,
            Kind::Queen => 900,
            Kind::King => 20_000,
        }
    }

    fn letter(self) -> char {
        ['p', 'n', 'b', 'r', 'q', 'k'][self as usize]
    }

    fn from_letter(c: char) -> Option<Kind> {
        Some(match c.to_ascii_lowercase() {
            'p' => Kind::Pawn,
            'n' => Kind::Knight,
            'b' => Kind::Bishop,
            'r' => Kind::Rook,
            'q' => Kind::Queen,
            'k' => Kind::King,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Piece {
    color: Color,
    kind: Kind,
}

impl From<Piece> for char {
    fn from(p: Piece) -> char {
        let c = p.kind.letter();
        if p.color == Color::White { c.to_ascii_uppercase() } else { c }
    }
}

/// 0 = a1, 7 = h1, 63 = h8.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Square(u8);

impl Square {
    fn new(file: i8, rank: i8) -> Option<Square> {
        if (0..8).contains(&file) && (0..8).contains(&rank) {
            Some(Square((rank * 8 + file) as u8))
        } else {
            None
        }
    }

    fn file(self) -> i8 {
        (self.0 & 7) as i8
    }

    fn rank(self) -> i8 {
        (self.0 >> 3) as i8
    }

    fn offset(self, (df, dr): (i8, i8)) -> Option<Square> {
        Square::new(self.file() + df, self.rank() + dr)
    }

        fn all() -> impl DoubleEndedIterator<Item = Square> + ExactSizeIterator {
        (0..64u8).map(Square)
    }

    fn parse(s: &str) -> Option<Square> {
        match s.as_bytes() {
            [f @ b'a'..=b'h', r @ b'1'..=b'8'] => Some(Square((r - b'1') * 8 + (f - b'a'))),
            _ => None,
        }
    }
}

impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", (b'a' + self.file() as u8) as char, self.rank() + 1)
    }
}

impl fmt::Debug for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Special {
    Quiet,
    DoublePush,
    EnPassant,
    Castle,
    Promote(Kind),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Move {
    from: Square,
    to: Square,
    special: Special,
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.from, self.to)?;
        if let Special::Promote(k) = self.special {
            write!(f, "{}", k.letter())?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Castling(u8);

impl Castling {
    const LETTERS: [(char, u8); 4] = [('K', 1), ('Q', 2), ('k', 4), ('q', 8)];

    fn has(self, color: Color, short: bool) -> bool {
        self.0 & Self::bit(color, short) != 0
    }

    fn bit(color: Color, short: bool) -> u8 {
        let base = if short { 1 } else { 2 };
        match color {
            Color::White => base,
            Color::Black => base << 2,
        }
    }

    /// Rights that end when something moves from or to this square.
    fn lost_at(sq: Square) -> u8 {
        match sq.0 {
            0 => 2,
            7 => 1,
            4 => 3,
            56 => 8,
            63 => 4,
            60 => 12,
            _ => 0,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Board {
    squares: [Option<Piece>; 64],
    turn: Color,
    castling: Castling,
    en_passant: Option<Square>,
    halfmoves: u16,
    fullmove: u16,
    kings: [Square; 2],
}

impl Index<Square> for Board {
    type Output = Option<Piece>;

    fn index(&self, sq: Square) -> &Option<Piece> {
        &self.squares[sq.0 as usize]
    }
}

impl IndexMut<Square> for Board {
    fn index_mut(&mut self, sq: Square) -> &mut Option<Piece> {
        &mut self.squares[sq.0 as usize]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FenError {
    MissingField(&'static str),
    BadPiece(char),
    BadRank { rank: usize, width: usize },
    BadSquare(String),
    BadTurn(String),
    Kings(Color),
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use FenError::*;
        match self {
            MissingField(name) => write!(f, "missing field: {name}"),
            BadPiece(c) => write!(f, "unknown piece '{c}'"),
            BadRank { rank, width } => write!(f, "rank {rank} has {width} squares"),
            BadSquare(s) => write!(f, "bad square {s:?}"),
            BadTurn(s) => write!(f, "bad side to move {s:?}"),
            Kings(c) => write!(f, "{c:?} needs exactly one king"),
        }
    }
}

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const KIWIPETE: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

const KNIGHT: [(i8, i8); 8] = [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)];
const DIAGONAL: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, -1), (-1, 1)];
const STRAIGHT: [(i8, i8); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];
const ALL_DIRECTIONS: [(i8, i8); 8] =
    [(1, 1), (1, -1), (-1, -1), (-1, 1), (0, 1), (1, 0), (0, -1), (-1, 0)];

/// What is needed to take a move back.
#[derive(Clone, Copy)]
struct Undo {
    captured: Option<Piece>,
    castling: Castling,
    en_passant: Option<Square>,
    halfmoves: u16,
}

impl Board {
    fn from_fen(fen: &str) -> Result<Board, FenError> {
        let mut fields = fen.split_whitespace();
        let placement = fields.next().ok_or(FenError::MissingField("placement"))?;
        let mut squares = [None; 64];
        let mut kings = [None; 2];
        let mut ranks = 0;
        for (i, row) in placement.split('/').enumerate() {
            let mut file = 0;
            for c in row.chars() {
                if let Some(n) = c.to_digit(10) {
                    file += n as usize;
                    continue;
                }
                let kind = Kind::from_letter(c).ok_or(FenError::BadPiece(c))?;
                let color = if c.is_uppercase() { Color::White } else { Color::Black };
                if i > 7 || file > 7 {
                    return Err(FenError::BadRank { rank: 8usize.saturating_sub(i), width: file + 1 });
                }
                let sq = (7 - i) * 8 + file;
                if kind == Kind::King && kings[color as usize].replace(Square(sq as u8)).is_some() {
                    return Err(FenError::Kings(color));
                }
                squares[sq] = Some(Piece { color, kind });
                file += 1;
            }
            if file != 8 {
                return Err(FenError::BadRank { rank: 8 - i, width: file });
            }
            ranks += 1;
        }
        if ranks != 8 {
            return Err(FenError::BadRank { rank: 8 - ranks, width: 0 });
        }
        let turn = match fields.next() {
            Some("w") => Color::White,
            Some("b") => Color::Black,
            Some(other) => return Err(FenError::BadTurn(other.to_string())),
            None => return Err(FenError::MissingField("side to move")),
        };
        let rights = fields.next().ok_or(FenError::MissingField("castling"))?;
        let castling = Castling::LETTERS
            .iter()
            .filter(|(c, _)| rights.contains(*c))
            .fold(Castling::default(), |acc, (_, bit)| Castling(acc.0 | bit));
        let en_passant = match fields.next() {
            None | Some("-") => None,
            Some(s) => Some(Square::parse(s).ok_or_else(|| FenError::BadSquare(s.to_string()))?),
        };
        let mut number = |default: u16| fields.next().and_then(|s| s.parse().ok()).unwrap_or(default);
        let halfmoves = number(0);
        let fullmove = number(1);
        let kings = [
            kings[0].ok_or(FenError::Kings(Color::White))?,
            kings[1].ok_or(FenError::Kings(Color::Black))?,
        ];
        Ok(Board { squares, turn, castling, en_passant, halfmoves, fullmove, kings })
    }

    fn to_fen(&self) -> String {
        let mut out = String::new();
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                match self.squares[rank * 8 + file] {
                    None => empty += 1,
                    Some(p) => {
                        if empty > 0 {
                            out += &empty.to_string();
                            empty = 0;
                        }
                        out.push(p.into());
                    }
                }
            }
            if empty > 0 {
                out.push(char::from_digit(empty, 10).unwrap());
            }
            if rank > 0 {
                out.push('/');
            }
        }
        let mut rights: String =
            Castling::LETTERS.iter().filter(|(_, b)| self.castling.0 & b != 0).map(|(c, _)| *c).collect();
        if rights.is_empty() {
            rights.push('-');
        }
        let turn = if self.turn == Color::White { 'w' } else { 'b' };
        let ep = self.en_passant.map_or_else(|| "-".to_string(), |s| s.to_string());
        format!("{out} {turn} {rights} {ep} {} {}", self.halfmoves, self.fullmove)
    }

    fn pieces(&self, color: Color) -> impl Iterator<Item = (Square, Kind)> + '_ {
        self.squares.iter().enumerate().filter_map(move |(i, p)| match p {
            Some(p) if p.color == color => Some((Square(i as u8), p.kind)),
            _ => None,
        })
    }

    fn holds(&self, sq: Option<Square>, color: Color, kinds: &[Kind]) -> bool {
        sq.and_then(|s| self[s]).is_some_and(|p| p.color == color && kinds.contains(&p.kind))
    }

    fn attacked(&self, sq: Square, by: Color) -> bool {
        let back = if by == Color::White { -1 } else { 1 };
        if self.holds(sq.offset((-1, back)), by, &[Kind::Pawn]) || self.holds(sq.offset((1, back)), by, &[Kind::Pawn]) {
            return true;
        }
        if KNIGHT.iter().any(|d| self.holds(sq.offset(*d), by, &[Kind::Knight])) {
            return true;
        }
        if ALL_DIRECTIONS.iter().any(|&d| self.holds(sq.offset(d), by, &[Kind::King])) {
            return true;
        }
        let ray = |dirs: &[(i8, i8)], kinds: &[Kind]| {
            dirs.iter().any(|&d| {
                let mut at = sq.offset(d);
                while let Some(s) = at {
                    if self[s].is_some() {
                        return self.holds(at, by, kinds);
                    }
                    at = s.offset(d);
                }
                false
            })
        };
        ray(&DIAGONAL, &[Kind::Bishop, Kind::Queen]) || ray(&STRAIGHT, &[Kind::Rook, Kind::Queen])
    }

    fn in_check(&self, color: Color) -> bool {
        self.attacked(self.kings[color as usize], !color)
    }

    fn slide(&self, from: Square, dirs: &[(i8, i8)], out: &mut Vec<Move>) {
        for &d in dirs {
            let mut at = from.offset(d);
            while let Some(to) = at {
                match self[to] {
                    None => out.push(Move { from, to, special: Special::Quiet }),
                    Some(p) => {
                        if p.color != self.turn {
                            out.push(Move { from, to, special: Special::Quiet });
                        }
                        break;
                    }
                }
                at = to.offset(d);
            }
        }
    }

    fn pawn(&self, from: Square, out: &mut Vec<Move>) {
        let (dir, home, last) = match self.turn {
            Color::White => (1, 1, 7),
            Color::Black => (-1, 6, 0),
        };
        let mut add = |to: Square, special| {
            if to.rank() == last {
                out.extend(PROMOTIONS.map(|k| Move { from, to, special: Special::Promote(k) }));
            } else {
                out.push(Move { from, to, special });
            }
        };
        if let Some(to) = from.offset((0, dir)).filter(|&t| self[t].is_none()) {
            add(to, Special::Quiet);
            if from.rank() == home {
                if let Some(to) = to.offset((0, dir)).filter(|&t| self[t].is_none()) {
                    add(to, Special::DoublePush);
                }
            }
        }
        for df in [-1, 1] {
            let Some(to) = from.offset((df, dir)) else { continue };
            if self[to].is_some_and(|p| p.color != self.turn) {
                add(to, Special::Quiet);
            } else if self.en_passant == Some(to) {
                add(to, Special::EnPassant);
            }
        }
    }

    fn castles(&self, king: Square, out: &mut Vec<Move>) {
        for (short, between, path) in [(true, 5..=6, [5, 6]), (false, 1..=3, [3, 2])] {
            if !self.castling.has(self.turn, short) {
                continue;
            }
            let base = king.0 - 4;
            let free = between.clone().all(|f| self.squares[(base + f) as usize].is_none());
            if free && !self.in_check(self.turn) && path.iter().all(|f| !self.attacked(Square(base + f), !self.turn)) {
                out.push(Move { from: king, to: Square(base + path[1]), special: Special::Castle });
            }
        }
    }

    /// Moves that may leave the own king in check.
    fn pseudo_moves(&self) -> Vec<Move> {
        let mut out = Vec::with_capacity(48);
        for (from, kind) in self.pieces(self.turn) {
            match kind {
                Kind::Pawn => self.pawn(from, &mut out),
                Kind::Bishop => self.slide(from, &DIAGONAL, &mut out),
                Kind::Rook => self.slide(from, &STRAIGHT, &mut out),
                Kind::Queen => self.slide(from, &ALL_DIRECTIONS, &mut out),
                Kind::Knight | Kind::King => {
                    let steps = if kind == Kind::Knight { &KNIGHT } else { &ALL_DIRECTIONS };
                    out.extend(
                        steps
                            .iter()
                            .filter_map(|&d| from.offset(d))
                            .filter(|&to| self[to].is_none_or(|p| p.color != self.turn))
                            .map(|to| Move { from, to, special: Special::Quiet }),
                    );
                    if kind == Kind::King {
                        self.castles(from, &mut out);
                    }
                }
            }
        }
        out
    }

    fn make(&mut self, m: Move) -> Undo {
        let piece = self[m.from].take().expect("a piece to move");
        let undo_state = (self.castling, self.en_passant, self.halfmoves);
        let mut captured = self[m.to].take();
        self.en_passant = None;
        self[m.to] = Some(piece);
        match m.special {
            Special::Quiet => {}
            Special::DoublePush => self.en_passant = Some(Square((m.from.0 + m.to.0) / 2)),
            Special::EnPassant => captured = self[Square(m.from.0 / 8 * 8 + m.to.0 % 8)].take(),
            Special::Castle => {
                let (rook_from, rook_to) =
                    if m.to > m.from { (m.to.0 + 1, m.to.0 - 1) } else { (m.to.0 - 2, m.to.0 + 1) };
                let rook = self[Square(rook_from)].take();
                self[Square(rook_to)] = rook;
            }
            Special::Promote(kind) => self[m.to] = Some(Piece { kind, ..piece }),
        }
        if piece.kind == Kind::King {
            self.kings[self.turn as usize] = m.to;
        }
        self.castling.0 &= !(Castling::lost_at(m.from) | Castling::lost_at(m.to));
        self.halfmoves = if captured.is_some() || piece.kind == Kind::Pawn { 0 } else { self.halfmoves + 1 };
        self.fullmove += u16::from(self.turn == Color::Black);
        self.turn = !self.turn;
        let (castling, en_passant, halfmoves) = undo_state;
        Undo { captured, castling, en_passant, halfmoves }
    }

    fn unmake(&mut self, m: Move, undo: Undo) {
        self.turn = !self.turn;
        self.fullmove -= u16::from(self.turn == Color::Black);
        self.castling = undo.castling;
        self.en_passant = undo.en_passant;
        self.halfmoves = undo.halfmoves;
        let mut piece = self[m.to].take().expect("the moved piece");
        match m.special {
            Special::EnPassant => self[Square(m.from.0 / 8 * 8 + m.to.0 % 8)] = undo.captured,
            Special::Castle => {
                let (rook_from, rook_to) =
                    if m.to > m.from { (m.to.0 + 1, m.to.0 - 1) } else { (m.to.0 - 2, m.to.0 + 1) };
                self[Square(rook_from)] = self[Square(rook_to)].take();
            }
            Special::Promote(_) => {
                piece.kind = Kind::Pawn;
                self[m.to] = undo.captured;
            }
            Special::Quiet | Special::DoublePush => self[m.to] = undo.captured,
        }
        if piece.kind == Kind::King {
            self.kings[self.turn as usize] = m.from;
        }
        self[m.from] = Some(piece);
    }

    fn legal_moves(&mut self) -> Vec<Move> {
        let side = self.turn;
        let mut moves = self.pseudo_moves();
        moves.retain(|&m| {
            let undo = self.make(m);
            let ok = !self.in_check(side);
            self.unmake(m, undo);
            ok
        });
        moves
    }

    fn perft(&mut self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let side = self.turn;
        let mut nodes = 0;
        for m in self.pseudo_moves() {
            let undo = self.make(m);
            if !self.in_check(side) {
                nodes += self.perft(depth - 1);
            }
            self.unmake(m, undo);
        }
        nodes
    }

    fn find_move(&mut self, text: &str) -> Option<Move> {
        self.legal_moves().into_iter().find(|m| m.to_string() == text)
    }

    fn evaluate(&self) -> i32 {
        let side = |color: Color| -> i32 {
            self.pieces(color)
                .map(|(sq, kind)| {
                    let (f, r) = (i32::from(sq.file()), i32::from(sq.rank()));
                    let advance = if color == Color::White { r } else { 7 - r };
                    let center = 6 - ((2 * f - 7).abs() + (2 * r - 7).abs()) / 2;
                    kind.value()
                        + match kind {
                            Kind::Pawn => advance * 5 + center,
                            Kind::Knight | Kind::Bishop => center * 6,
                            Kind::Queen => center,
                            Kind::Rook => 5 * i32::from(advance == 6),
                            Kind::King => -center * 4,
                        }
                })
                .sum()
        };
        side(self.turn) - side(!self.turn)
    }
}

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (rank, row) in self.squares.chunks(8).enumerate().rev() {
            write!(f, "{} ", rank + 1)?;
            for sq in row {
                write!(f, " {}", sq.map_or('.', char::from))?;
            }
            writeln!(f)?;
        }
        writeln!(f, "   a b c d e f g h")
    }
}

const MATE: i32 = 1_000_000;

#[derive(Default, Debug)]
struct Search {
    nodes: u64,
    cutoffs: u64,
    killers: Vec<[Option<(Square, Square)>; 2]>,
}

impl Search {
    fn order(&self, board: &Board, moves: &mut [Move], ply: usize) {
        let killers = self.killers.get(ply).copied().unwrap_or_default();
        moves.sort_by_cached_key(|m| {
            let gain = match (board[m.to], board[m.from]) {
                (Some(victim), Some(attacker)) => victim.kind.value() * 10 - attacker.kind.value(),
                _ if killers.contains(&Some((m.from, m.to))) => 500,
                _ => 0,
            };
            let promotion = if let Special::Promote(k) = m.special { k.value() * 10 } else { 0 };
            std::cmp::Reverse(gain + promotion)
        });
    }

    fn quiesce(&mut self, board: &mut Board, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        let stand = board.evaluate();
        if stand >= beta {
            return stand;
        }
        alpha = alpha.max(stand);
        let side = board.turn;
        let mut moves = board.pseudo_moves();
        moves.retain(|m| board[m.to].is_some());
        self.order(board, &mut moves, usize::MAX);
        let mut best = stand;
        for m in moves {
            let undo = board.make(m);
            let score = if board.in_check(side) { None } else { Some(-self.quiesce(board, -beta, -alpha)) };
            board.unmake(m, undo);
            let Some(score) = score else { continue };
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                self.cutoffs += 1;
                break;
            }
        }
        best
    }

    fn negamax(&mut self, board: &mut Board, depth: u32, ply: usize, mut alpha: i32, beta: i32) -> (i32, Option<Move>) {
        if depth == 0 {
            return (self.quiesce(board, alpha, beta), None);
        }
        self.nodes += 1;
        let mut moves = board.legal_moves();
        if moves.is_empty() {
            let score = if board.in_check(board.turn) { ply as i32 - MATE } else { 0 };
            return (score, None);
        }
        self.order(board, &mut moves, ply);
        let mut best = (-MATE * 2, None);
        for m in moves {
            let undo = board.make(m);
            let (score, _) = self.negamax(board, depth - 1, ply + 1, -beta, -alpha);
            board.unmake(m, undo);
            if -score > best.0 {
                best = (-score, Some(m));
            }
            alpha = alpha.max(best.0);
            if alpha >= beta {
                self.cutoffs += 1;
                if board[m.to].is_none() {
                    if self.killers.len() <= ply {
                        self.killers.resize(ply + 1, [None; 2]);
                    }
                    let slot = &mut self.killers[ply];
                    slot.swap(0, 1);
                    slot[0] = Some((m.from, m.to));
                }
                break;
            }
        }
        best
    }
}

fn best_move(board: &mut Board, depth: u32) -> (i32, Option<Move>, Search) {
    let mut search = Search::default();
    let mut result = (0, None);
    for d in 1..=depth {
        result = search.negamax(board, d, 0, -MATE * 2, MATE * 2);
        if result.0.abs() > MATE - 100 {
            break;
        }
    }
    (result.0, result.1, search)
}

fn main() {
    let depth: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(3);
    let mut board = Board::from_fen(START).unwrap();
    print!("{board}");
    for (name, fen) in [
        ("start", START),
        ("kiwipete", KIWIPETE),
        ("endgame", "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"),
        ("promotions", "n1n5/PPPk4/8/8/8/8/4Kppp/5N1N b - - 0 1"),
    ] {
        let mut b = Board::from_fen(fen).unwrap();
        let counts: Vec<u64> = (1..=depth).map(|d| b.perft(d)).collect();
        println!("{name}: {counts:?} {}", if b.to_fen() == fen { "restored" } else { "CHANGED" });
    }
    for text in ["e2e4", "c7c5", "g1f3", "d7d6", "f1b5", "c8d7", "e1g1", "e1g1", "a7a6"] {
        match board.find_move(text) {
            Some(m) => {
                board.make(m);
            }
            None => println!("{text} is not legal here"),
        }
    }
    println!("{}", board.to_fen());
    print!("{board}");
    for fen in [
        "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
        "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
        "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
        KIWIPETE,
    ] {
        let mut b = Board::from_fen(fen).unwrap();
        let (score, m, s) = best_move(&mut b, 2);
        let m = m.map(|m| m.to_string()).unwrap_or("none".into());
        println!("best {m} score {score} nodes {} cutoffs {}", s.nodes, s.cutoffs);
    }
    for bad in [
        "",
        "8/8/8/8/8/8/8/8 w - - 0 1",
        "9/8/8/8/8/8/8/8 w - -",
        "x7/8/8/8/8/8/8/8 w - -",
        "k7/8/8/8/8/8/8/K7 x - -",
        "k7/8/8/8/8/8/8/K7 w - e9",
        "k7/8/8/8/8/8/8/K7",
        "kk6/8/8/8/8/8/8/K7 w",
    ] {
        match Board::from_fen(bad) {
            Ok(_) => println!("{bad:?} was accepted"),
            Err(e) => println!("{bad:?}: {e}"),
        }
    }
}

#[test]
fn squares() {
    assert_eq!(Square::parse("e4").map(|s| s.0), Some(28));
    assert_eq!(Square::parse("i1"), None);
    assert_eq!(Square::all().rev().next().unwrap().to_string(), "h8");
    assert_eq!(Square::all().len(), 64);
}

#[test]
fn perft_start() {
    let mut b = Board::from_fen(START).unwrap();
    assert_eq!(b.perft(1), 20);
    assert_eq!(b.perft(2), 400);
    assert_eq!(b.perft(3), 8902);
}

#[test]
fn perft_kiwipete() {
    let mut b = Board::from_fen(KIWIPETE).unwrap();
    assert_eq!((b.perft(1), b.perft(2)), (48, 2039));
}

#[test]
fn make_and_unmake() {
    let mut b = Board::from_fen(KIWIPETE).unwrap();
    let before = b.clone();
    for m in b.legal_moves() {
        let u = b.make(m);
        assert_ne!(b, before);
        b.unmake(m, u);
        assert_eq!(b, before, "after {m}");
    }
}

#[test]
fn finds_mate() {
    let mut b = Board::from_fen("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1").unwrap();
    let (score, m, _) = best_move(&mut b, 3);
    assert_eq!(m.unwrap().to_string(), "d1d8");
    assert!(score > MATE - 10);
}

#[test]
fn fen_errors() {
    assert_eq!(Board::from_fen("7/8 w"), Err(FenError::BadRank { rank: 8, width: 7 }));
    assert_eq!(Board::from_fen("8/8/8/8/8/8/8/K7 w - -"), Err(FenError::Kings(Color::Black)));
}
