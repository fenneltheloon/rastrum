//! Compiling off the main thread. One thread checks the project and
//! compiles the previews, so that the caches carry over from one
//! compilation to the next and typing never waits.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::futures::channel::{mpsc, oneshot};
use iced::Task;
use rastrum_cli::session::{self, Checked, Compiled, View};

/// Compile these views of a file's project.
pub struct Request {
    pub path: PathBuf,
    pub views: Vec<View>,
}

#[derive(Clone)]
pub enum Done {
    Checked(PathBuf, Option<Arc<Checked>>),
    Compiled(PathBuf, View, Compiled),
    /// Another version of Rastrum is being fetched for the project; empty
    /// when that is over.
    Fetching(String),
}

impl std::fmt::Debug for Done {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Done::Checked(p, _) => write!(f, "Checked({})", p.display()),
            Done::Fetching(what) => write!(f, "Fetching({what})"),
            Done::Compiled(p, v, _) => write!(f, "Compiled({}, {v:?})", p.display()),
        }
    }
}

/// How long typing pauses before it is compiled.
const PAUSE: Duration = Duration::from_millis(90);

/// The main thread's 8 MB, which deeply nested scores may need.
const STACK: usize = 16 << 20;

pub fn start() -> (std::sync::mpsc::Sender<Request>, mpsc::UnboundedReceiver<Done>) {
    let (tx, rx) = std::sync::mpsc::channel::<Request>();
    let (out, done) = mpsc::unbounded();
    let work = move || {
        while let Ok(mut req) = rx.recv() {
            // Only the last request matters.
            while let Ok(newer) = rx.recv_timeout(PAUSE) {
                req = newer;
            }
            let fetching = session::to_fetch(&req.path);
            if let Some(what) = &fetching {
                let _ = out.unbounded_send(Done::Fetching(what.clone()));
            }
            let checked = guarded(|| session::check(&req.path)).ok().flatten().map(Arc::new);
            if fetching.is_some() {
                let _ = out.unbounded_send(Done::Fetching(String::new()));
            }
            if out.unbounded_send(Done::Checked(req.path.clone(), checked)).is_err() {
                return;
            }
            for view in &req.views {
                let compiled = guarded(|| session::compile(&req.path, view)).unwrap_or_else(|e| Compiled::failed(req.path.clone(), e));
                let _ = out.unbounded_send(Done::Compiled(req.path.clone(), view.clone(), compiled));
            }
            session::evict(req.views.len());
        }
    };
    std::thread::Builder::new().name("compile".into()).stack_size(STACK).spawn(work).expect("a thread to compile on");
    (tx, done)
}

/// Run `f`, turning a panic into an error, so that a bug in the engraver
/// costs a message and not the user's unsaved text.
fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|e| {
        let what = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        format!("{} while working on this score: {what}", crate::report::BUG)
    })
}

/// Run something slow on a thread of its own.
pub fn background<T: Send + 'static, M: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, message: impl Fn(Result<T, String>) -> M + Send + 'static) -> Task<M> {
    let (tx, rx) = oneshot::channel();
    let spawned = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        let _ = tx.send(guarded(f));
    });
    Task::perform(
        async move {
            spawned.map_err(|e| e.to_string())?;
            rx.await.unwrap_or_else(|_| Err("stopped".into()))
        },
        message,
    )
}
