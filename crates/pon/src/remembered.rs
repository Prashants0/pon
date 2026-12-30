//! What the background process remembers of the files it was asked about.
use crate::engine::{Engine, Real};
use crate::exec::TestRun;
use crate::files::{Disk, Made};
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 32;

/// What is known of a program, of its files, and of what macros make of them, also for tests.
pub struct Kept { pub engine: Engine<Real>, pub disk: Disk, pub made: Made }
impl Default for Kept { fn default() -> Self { Kept { engine: Engine::new(Real::HOST), disk: Disk::default(), made: Made::default() } } }

/// Most recently used last.
#[derive(Default)]
pub struct Remembered(Vec<(PathBuf, Kept)>);

impl Remembered {
    /// What is known of `path`, dropping the least recently used one if there are too many.
    pub fn of(&mut self, path: &Path) -> &mut Kept {
        let files = &mut self.0;
        match files.iter().position(|(p, _)| p == path) {
            Some(i) => { let f = files.remove(i); files.push(f); }
            None => {
                if files.len() >= MAX_FILES { files.remove(0); }
                files.push((path.to_path_buf(), Kept::default()));
            }
        }
        &mut files.last_mut().unwrap().1
    }
    /// The tests of `path` that passed need not run again.
    pub fn tested(&mut self, path: Option<&Path>, run: &TestRun) {
        let Some((_, Kept { engine, .. })) = self.0.iter_mut().find(|(p, _)| Some(p.as_path()) == path) else { return };
        // Each has numbers of its own. If the other one is a newer one, its generations are too.
        let engine = if run.another { engine.for_tests.as_deref_mut() } else { Some(engine) };
        if let Some(engine) = engine { run.record(engine) }
    }
}
