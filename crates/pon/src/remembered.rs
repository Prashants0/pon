//! What the background process remembers of the files it was asked about.
use crate::engine::{Engine, Real};
use crate::exec::TestRun;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 32;

/// Most recently used last.
#[derive(Default)]
pub struct Remembered(Vec<(PathBuf, Engine<Real>)>);

impl Remembered {
    /// The engine for `path`, dropping the least recently used one if there are too many.
    pub fn engine(&mut self, path: &Path) -> &mut Engine<Real> {
        let files = &mut self.0;
        match files.iter().position(|(p, _)| p == path) {
            Some(i) => { let f = files.remove(i); files.push(f); }
            None => {
                if files.len() >= MAX_FILES { files.remove(0); }
                files.push((path.to_path_buf(), Engine::new(Real::HOST)));
            }
        }
        &mut files.last_mut().unwrap().1
    }
    /// The tests of `path` that passed need not run again.
    pub fn tested(&mut self, path: Option<&Path>, run: &TestRun) {
        let Some((_, engine)) = self.0.iter_mut().find(|(p, _)| Some(p.as_path()) == path) else { return };
        // Each has numbers of its own. If the other one is a newer one, its generations are too.
        let engine = if run.another { engine.for_tests.as_deref_mut() } else { Some(engine) };
        if let Some(engine) = engine { for sym in run.passed() { engine.record_pass(sym, run.generation); } }
    }
}
