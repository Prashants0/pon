//! A small language for state machines.
use std::fmt::Debug;

trait Machine {
    type State: Debug + Copy + PartialEq;
    type Event: Debug + Copy;
    fn step(state: Self::State, event: Self::Event) -> Option<Self::State>;
}

macro_rules! state_machine {
    (
        machine $machine:ident {
            states { $($state:ident),* $(,)? }
            events { $($event:ident),* $(,)? }
            start $start:ident;
            $( $from:ident on $on:ident => $to:ident $(do $action:block)? ; )*
        }
    ) => {
        #[allow(non_snake_case)]
        mod $machine {
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub enum State { $($state),* }
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub enum Event { $($event),* }
            pub struct Machine;
            pub const START: State = State::$start;
            impl super::Machine for Machine {
                type State = State;
                type Event = Event;
                fn step(state: State, event: Event) -> Option<State> {
                    match (state, event) {
                        $(
                            (State::$from, Event::$on) => {
                                $($action)?
                                Some(State::$to)
                            }
                        )*
                        #[allow(unreachable_patterns)]
                        _ => None,
                    }
                }
            }
            pub fn describe() -> Vec<(&'static str, &'static str, &'static str)> {
                vec![$((stringify!($from), stringify!($on), stringify!($to))),*]
            }
        }
    };
}

state_machine! {
    machine door {
        states { Open, Closed, Locked }
        events { Push, Pull, Turn }
        start Closed;
        Open on Push => Closed do { println!("  bang"); };
        Closed on Pull => Open;
        Closed on Turn => Locked do { println!("  click"); };
        Locked on Turn => Closed;
    }
}

state_machine! {
    machine light {
        states { Red, Green, Yellow, }
        events { Tick, Break }
        start Red;
        Red on Tick => Green;
        Green on Tick => Yellow;
        Yellow on Tick => Red;
        Red on Break => Yellow;
        Green on Break => Yellow;
    }
}

fn run<M: Machine>(start: M::State, events: &[M::Event]) -> M::State {
    let mut state = start;
    for &event in events {
        match M::step(state, event) {
            Some(next) => {
                println!("{state:?} --{event:?}--> {next:?}");
                state = next;
            }
            None => println!("{state:?} does not know {event:?}"),
        }
    }
    state
}

macro_rules! events {
    ($m:ident: $($e:ident)*) => { [$($m::Event::$e),*] };
}

fn main() {
    let end = run::<door::Machine>(door::START, &events![door: Pull Push Turn Pull Turn Pull]);
    println!("door is {end:?}");
    let end = run::<light::Machine>(light::START, &events!(light: Tick Tick Break Tick Break));
    println!("light is {end:?}");
    assert_eq!(end, light::State::Yellow);
    for (from, on, to) in door::describe() {
        println!("{from:>8} {on:<5} {to}");
    }
    println!("{}", light::describe().len());
}

#[cfg(test)]
mod tests {
    use super::{door, light, run, Machine};

    #[test]
    fn a_locked_door_stays() {
        use door::{Event::*, State::*};
        assert_eq!(door::Machine::step(Locked, Pull), None);
        assert_eq!(door::Machine::step(Locked, Turn), Some(Closed));
        assert_eq!(door::Machine::step(Closed, Push), None);
    }

    #[test]
    fn round() {
        assert_eq!(run::<light::Machine>(light::State::Red, &events!(light: Tick Tick Tick)), light::State::Red);
    }
}
