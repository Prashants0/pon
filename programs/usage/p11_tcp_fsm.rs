#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TcpState {
    Closed,
    Listen,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
}

#[derive(Debug, Clone, Copy)]
enum Event {
    PassiveOpen,
    ActiveOpen,
    RecvSyn,
    RecvSynAck,
    RecvAck,
    AppClose,
    RecvFin,
    Timeout,
}

#[derive(Debug, Clone, Copy)]
enum Action {
    None,
    SendSyn,
    SendSynAck,
    SendAck,
    SendFin,
}

struct TcpConn {
    state: TcpState,
    transitions: usize,
    actions: Vec<Action>,
}

impl TcpConn {
    fn new() -> Self {
        Self {
            state: TcpState::Closed,
            transitions: 0,
            actions: Vec::new(),
        }
    }

    fn handle(&mut self, ev: Event) -> Result<TcpState, String> {
        use Action::*;
        use Event::*;
        use TcpState::*;

        let (next, act) = match (self.state, ev) {
            (Closed, PassiveOpen) => (Listen, None),
            (Closed, ActiveOpen) => (SynSent, SendSyn),
            (Listen, RecvSyn) => (SynReceived, SendSynAck),
            (Listen, AppClose) => (Closed, None),
            (SynSent, RecvSynAck) => (Established, SendAck),
            (SynSent, RecvSyn) => (SynReceived, SendSynAck),
            (SynSent, AppClose) => (Closed, None),
            (SynReceived, RecvAck) => (Established, None),
            (SynReceived, AppClose) => (FinWait1, SendFin),
            (Established, AppClose) => (FinWait1, SendFin),
            (Established, RecvFin) => (CloseWait, SendAck),
            (FinWait1, RecvAck) => (FinWait2, None),
            (FinWait1, RecvFin) => (Closing, SendAck),
            (FinWait2, RecvFin) => (TimeWait, SendAck),
            (CloseWait, AppClose) => (LastAck, SendFin),
            (Closing, RecvAck) => (TimeWait, None),
            (LastAck, RecvAck) => (Closed, None),
            (TimeWait, Timeout) => (Closed, None),
            (st, e) => return Err(format!("invalid transition ({st:?}, {e:?})")),
        };

        self.state = next;
        self.transitions += 1;
        if !matches!(act, None) {
            self.actions.push(act);
        }
        Ok(next)
    }
}

fn run_scenario(name: &str, events: &[Event]) {
    let mut conn = TcpConn::new();
    println!("=== {name} ===");
    for &ev in events {
        match conn.handle(ev) {
            Ok(st) => println!("  {ev:?} -> {st:?}"),
            Err(err) => println!("  ERROR: {err}"),
        }
    }
    println!(
        "  final={:?} transitions={} actions={:?}",
        conn.state, conn.transitions, conn.actions
    );
}

fn main() {
    use Event::*;
    run_scenario(
        "client normal close",
        &[ActiveOpen, RecvSynAck, AppClose, RecvAck, RecvFin, Timeout],
    );
    run_scenario(
        "server passive close",
        &[PassiveOpen, RecvSyn, RecvAck, RecvFin, AppClose, RecvAck],
    );
    run_scenario(
        "simultaneous close + invalid",
        &[ActiveOpen, RecvSynAck, AppClose, RecvFin, RecvSyn, RecvAck, Timeout],
    );
}
