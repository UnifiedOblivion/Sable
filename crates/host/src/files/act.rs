//! What the windows ask of the engine that changes files. No file is changed
//! here, and until the engine is there nothing is offered that would need it.
use platform_win::listing::Binned;

/// One thing to be done, with all the engine has to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// These come out of the bin, each to where it was.
    Restore(Vec<Binned>),
    /// All that lies in the bin of this user goes for good. The engine asks
    /// the user before it begins.
    EmptyBin,
}
/// The engine as a window has it. The call may not wait: what comes of it is
/// told elsewhere, and the bin is read again when it has changed.
pub trait Engine {
    fn ask(&self, act: Act);
}
impl super::Manager {
    /// From now on there is somebody to ask. The commands for it are found
    /// behind `>` from then on.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "The engine comes with the next stage")
    )]
    pub fn employ(&mut self, engine: Box<dyn Engine>) {
        self.engine_of_files = Some(engine);
        self.shared.borrow_mut().acts = true
    }
    pub fn act(&self, act: Act) {
        if let Some(engine) = &self.engine_of_files {
            engine.ask(act)
        }
    }
}
