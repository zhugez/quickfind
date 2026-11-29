use quickfind_core::{Entry, Index, Root};
use std::{path::PathBuf, sync::mpsc, thread};

pub struct Request { pub id: u64, pub query: String, pub rebuild: bool }
pub enum Reply { Indexed { count: usize, skipped: usize, capped: bool }, Hits { id: u64, hits: Vec<Entry> } }
pub fn roots() -> Vec<Root> {
    let mut roots = vec![];
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() { if arg == "--root" { if let Some(path) = args.next() { roots.push(Root { path: PathBuf::from(path), apps: false }); } } }
    if roots.is_empty() { if let Some(home) = std::env::var_os("USERPROFILE") { for name in ["Desktop", "Documents", "Downloads", "Pictures", "Projects", "source", "OneDrive"] { let path = PathBuf::from(&home).join(name); if path.is_dir() { roots.push(Root { path, apps: false }); } } } }
    for key in ["APPDATA", "PROGRAMDATA"] { if let Some(base) = std::env::var_os(key) { let path = PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs"); if path.is_dir() { roots.push(Root { path, apps: true }); } } }
    roots
}
pub fn start() -> (mpsc::Sender<Request>, async_channel::Receiver<Reply>) {
    let (tx, rx) = mpsc::channel::<Request>();
    let (reply, ui_rx) = async_channel::unbounded();
    thread::spawn(move || {
        let roots = roots();
        let mut index = Index::build(&roots, 250_000);
        let announce = |index: &Index| reply.send_blocking(Reply::Indexed { count:index.len(), skipped:index.skipped, capped:index.capped });
        if announce(&index).is_err() { return; }
        while let Ok(mut req) = rx.recv() {
            // Coalesce queued requests; preserve explicit rebuild even when followed by typing.
            while let Ok(next) = rx.try_recv() { req = Request { rebuild: req.rebuild || next.rebuild, ..next }; }
            if req.rebuild { index = Index::build(&roots, 250_000); if announce(&index).is_err() { return; } }
            let hits = index.search(&req.query, 8);
            if reply.send_blocking(Reply::Hits { id: req.id, hits }).is_err() { break; }
        }
    });
    (tx, ui_rx)
}
