use quickfind_core::{Entry, Index, Root};
use std::{path::PathBuf, sync::mpsc, thread};

pub struct Request { pub id: u64, pub query: String, pub rebuild: bool, pub web: Option<crate::web::Provider> }
pub fn submit_web(id: u64, provider: crate::web::Provider, query: String, tx: mpsc::Sender<Request>) -> bool { tx.send(Request { id, query, rebuild:false, web:Some(provider) }).is_ok() }
pub enum Reply { Indexed { count: usize, skipped: usize, capped: bool }, Hits { id: u64, hits: Vec<Entry> }, WebError { id: u64, message: String } }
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
        let (web_tx, web_rx) = mpsc::sync_channel::<Request>(1);
        let web_reply = reply.clone();
        thread::spawn(move || { while let Ok(req) = web_rx.recv() { if let Some(provider) = req.web { let result = match crate::web::search(provider, &req.query) { Ok(hits) => Reply::Hits { id:req.id, hits }, Err(message) => Reply::WebError { id:req.id, message } }; if web_reply.send_blocking(result).is_err() { break; } } } });
        let mut deferred = None;
        while let Some(mut req) = deferred.take().or_else(|| rx.recv().ok()) {
            // Explicit web submissions are never triggered by typing. A bounded worker prevents request storms.
            if req.web.is_some() { let id = req.id; if web_tx.try_send(req).is_err() { let _ = reply.send_blocking(Reply::WebError { id, message: "Web search busy. Try again shortly.".into() }); } continue; }
            // Coalesce local requests only; preserve the ordering of explicit web submissions.
            while let Ok(next) = rx.try_recv() {
                if next.web.is_some() { deferred = Some(next); break; }
                req = Request { rebuild: req.rebuild || next.rebuild, ..next };
            }
            if req.rebuild { index = Index::build(&roots, 250_000); if announce(&index).is_err() { return; } }
            let hits = index.search(&req.query, 8);
            if reply.send_blocking(Reply::Hits { id: req.id, hits }).is_err() { break; }
        }
    });
    (tx, ui_rx)
}
