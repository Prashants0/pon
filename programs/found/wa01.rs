// WRONG YES. Tovi accepts all of this: `std::env::Args`, `fmt::Formatter`, `fmt::Arguments` and the
// builders `DebugStruct`, `DebugTuple`, `DebugList`, `DebugSet`, `DebugMap` are Send and Sync there.
// Right (rustc 2024): E0277 for each line; none of them is Send or Sync (also not inside of other types,
// such as `args().skip(1)` or `Peekable<Args>`).
// Root cause: `Types::auto_answer` goes by the fields that Tovi's own library gives these types (numbers, and
// markers such as `[&mut String; 0]`); its list of names (Rc, Weak, Ref, ..) leaves these out.
use std::fmt;
fn send<T: Send>(_: T) {}
fn sync<T: Sync>(_: &T) {}
struct P;
impl fmt::Display for P {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        sync(f);
        send(f);
        Ok(())
    }
}
impl fmt::Debug for P {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let d = f.debug_struct("P");
        sync(&d);
        send(d);
        Ok(())
    }
}
fn message(a: fmt::Arguments<'_>) {
    sync(&a);
    send(a);
}
fn main() {
    let a = std::env::args();
    sync(&a);
    send(a);
    send(std::env::args().skip(1));
}
