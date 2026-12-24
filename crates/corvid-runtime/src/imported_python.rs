//! What a call to an imported Python function names. A runtime built
//! without Python knows it too: it replays such calls and refuses live ones.

/// A typed function a program imports from Python.
#[derive(Clone, Copy)]
pub struct ImportedPython<'a> {
    /// The module as the source writes it, which is how traces name it.
    pub module: &'a str,
    pub member: &'a str,
    /// The project's own file, for a module written as a path.
    pub file: Option<&'a std::path::Path>,
    /// The effects the import declares.
    pub effects: &'a [String],
}
