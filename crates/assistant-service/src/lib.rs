//! The assistant's session service, `docs/designs/launcher-and-windows.md`: the service and its
//! socket (`serve`), the model servers it runs (`supervise`), and the commands `assistant start`,
//! `stop`, `status` (`launch`). The conversation is behind the trait `serve::Engine`; the program
//! `assistant` hands its engine in, so nothing here depends on the dialogue.

pub mod debug;
pub mod launch;
pub mod models;
pub mod serve;
pub mod supervise;
pub mod terminal;
pub mod tty;
pub mod unix;
