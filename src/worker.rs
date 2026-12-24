use quickfind_core::{Entry,Index};
use std::{sync::{mpsc,Arc,atomic::{AtomicBool,Ordering}},thread,time::{Duration,Instant}};
use notify::{RecursiveMode,Watcher};
pub struct Request{pub id:u64,pub query:String,pub rebuild:bool,pub web:Option<crate::web::Provider>}
pub fn submit_web(id:u64,provider:crate::web::Provider,query:String,tx:mpsc::Sender<Request>)->bool{
    tx.send(Request{id,query,rebuild:false,web:Some(provider)}).is_ok()
}
pub enum Reply{Indexed{count:usize,skipped:usize,capped:bool,cache_error:Option<String>},Hits{id:u64,hits:Vec<Entry>},WebError{id:u64,message:String}}
pub struct Run(Arc<AtomicBool>);
impl Drop for Run {
    fn drop(&mut self) { self.0.store(true, Ordering::Release); }
}
// Serialize snapshot writes across settings changes. Old scans may finish an
// in-flight write, but cannot replace a newer worker's snapshot.
static CACHE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn start(options: quickfind_core::roots::Options, use_cache: bool)->(mpsc::Sender<Request>,async_channel::Receiver<Reply>,Run){
    let(tx,rx)=mpsc::channel::<Request>();let(reply,ui_rx)=async_channel::unbounded();
    let stop = Arc::new(AtomicBool::new(false));
    let scan_stop = stop.clone();
    thread::spawn(move||{
        let roots=quickfind_core::roots::roots(&options);
        let cache=if use_cache{quickfind_core::cache::location()}else{None};
        let limit=options.limit();
        let initial=cache.as_ref().and_then(|p|quickfind_core::cache::load(p,&roots,limit).ok());
        let scan_roots=roots.clone();let scan_cache=cache.clone();
        let dirty=Arc::new(AtomicBool::new(false));let flag=dirty.clone();
        let (change_tx,change_rx)=mpsc::sync_channel::<std::path::PathBuf>(4096);
        let mut watcher=notify::recommended_watcher(move|event:notify::Result<notify::Event>|{
            match event { Ok(e) if e.kind.is_access()=>{}, Ok(e) if !e.need_rescan()&&!e.paths.is_empty()=>{for p in e.paths{if quickfind_core::cache::location().and_then(|x|x.parent().map(|d|p.starts_with(d))).unwrap_or(false){continue;}if change_tx.try_send(p).is_err(){flag.store(true,Ordering::Release);break;}}}, _=>{flag.store(true,Ordering::Release);} }
        }).ok();
        let mut partial=watcher.is_none();
        if let Some(w)=watcher.as_mut(){for r in &roots{if w.watch(&r.path,RecursiveMode::Recursive).is_err(){partial=true;}}}
        let(scan_tx,scan_rx)=mpsc::sync_channel::<()>(1);let(index_tx,index_rx)=mpsc::sync_channel::<(Index, Option<String>)>(1);
        thread::spawn(move || while scan_rx.recv().is_ok() {
            let stopped = || scan_stop.load(Ordering::Acquire);
            let Some(idx) = Index::build_until(&scan_roots, limit, stopped) else { break };
            let mut cache_error = None;
            if let Some(path) = &scan_cache {
                let _guard = CACHE_WRITE.lock().expect("cache writer");
                if stopped() { break; }
                if let Err(e) = quickfind_core::cache::save(path, &scan_roots, &idx) {
                    cache_error = Some(format!("Could not save index cache: {e}"));
                }
            }
            if index_tx.send((idx, cache_error)).is_err() { break; }
        });
        let mut ready=initial.is_some();let mut index=initial.unwrap_or_default();let mut scanning=scan_tx.try_send(()).is_ok();
        let mut paths=std::collections::HashSet::new();
        let mut last_scan=Instant::now();let mut changed:Option<Instant>=None;let mut last_local:Option<(u64,String)>=None;let mut deferred=None;
        let(web_tx,web_rx)=mpsc::sync_channel::<Request>(1);let web_reply=reply.clone();
        thread::spawn(move||{while let Ok(req)=web_rx.recv(){if let Some(provider)=req.web{let result=match crate::web::search(provider,&req.query){Ok(hits)=>Reply::Hits{id:req.id,hits},Err(message)=>Reply::WebError{id:req.id,message}};if web_reply.send_blocking(result).is_err(){break;}}}});
        loop{
            if let Ok((new_index, cache_error))=index_rx.try_recv(){
                index=new_index;ready=true;scanning=false;last_scan=Instant::now();
                if reply.send_blocking(Reply::Indexed{count:index.len(),skipped:index.skipped,capped:index.capped,cache_error}).is_err(){return;}
                if let Some((id,q))=&last_local{if reply.send_blocking(Reply::Hits{id:*id,hits:index.search(q,8)}).is_err(){return;}}
            }
            while let Ok(p)=change_rx.try_recv(){if paths.len()<4096{paths.insert(p);}else{dirty.store(true,Ordering::Release);}}
            if !scanning&&!paths.is_empty(){
                let batch:Vec<_>=paths.drain().collect();
                if !index.patch_leaves(&roots,&batch,limit){dirty.store(true,Ordering::Release);}else if let Some((id,q))=&last_local{
                    if reply.send_blocking(Reply::Hits{id:*id,hits:index.search(q,8)}).is_err(){return;}
                }
            }
            if dirty.swap(false,Ordering::AcqRel)&&changed.is_none(){changed=Some(Instant::now());}
            let due=changed.is_some_and(|t|t.elapsed()>=Duration::from_secs(2))&&last_scan.elapsed()>=Duration::from_secs(10);
            if !scanning&&(due||(partial&&last_scan.elapsed()>=Duration::from_secs(120))){scanning=scan_tx.try_send(()).is_ok();if scanning{changed=None;}}
            let mut req=if let Some(req)=deferred.take(){req}else{match rx.recv_timeout(Duration::from_millis(if scanning{100}else{500})){Ok(r)=>r,Err(mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break}};
            if req.web.is_some(){last_local=None;let id=req.id;if web_tx.try_send(req).is_err(){let _=reply.send_blocking(Reply::WebError{id,message:"Web search busy. Try again shortly.".into()});}continue;}
            while let Ok(next)=rx.try_recv(){if next.web.is_some(){deferred=Some(next);break;}req=Request{rebuild:req.rebuild||next.rebuild,..next};}
            if req.rebuild{if !scanning{scanning=scan_tx.try_send(()).is_ok();}else{changed=Some(Instant::now());}}
            last_local=Some((req.id,req.query.clone()));
            if ready&&!req.rebuild&&reply.send_blocking(Reply::Hits{id:req.id,hits:index.search(&req.query,8)}).is_err(){break;}
        }
    });(tx,ui_rx,Run(stop))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn open_search_follows_file_and_folder_changes() {
        let root = std::env::temp_dir().join(format!("fynix-live-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let options = quickfind_core::roots::Options { roots: vec![root.clone()], context: true, ..Default::default() };
        let (tx, rx, run) = start(options, false);
        tx.send(Request { id: 1, query: "livefile".into(), rebuild: false, web: None }).unwrap();
        // Results must update without a new query.
        let wait = |step: &str, expected: &[&str]| {
            let end = Instant::now() + Duration::from_secs(30);
            let mut last = Vec::new();
            while Instant::now() < end {
                match rx.try_recv() {
                    Ok(Reply::Hits { hits, .. }) => {
                        last = hits.into_iter().map(|e| e.name).collect();
                        last.sort();
                        if last == expected { return; }
                    }
                    Ok(_) => {}
                    Err(_) => thread::sleep(Duration::from_millis(20)),
                }
            }
            panic!("{step}: expected {expected:?}, last results {last:?}");
        };
        wait("first scan", &[]);
        fs::write(root.join("livefile a.txt"), "x").unwrap();
        wait("create", &["livefile a.txt"]);
        fs::rename(root.join("livefile a.txt"), root.join("livefile b.txt")).unwrap();
        wait("rename", &["livefile b.txt"]);
        fs::remove_file(root.join("livefile b.txt")).unwrap();
        wait("delete", &[]);
        // Folder changes need a full rescan, which runs at most every 10 seconds.
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/livefile c.txt"), "x").unwrap();
        wait("new folder", &["livefile c.txt"]);
        drop((tx, run));
        let _ = fs::remove_dir_all(root);
    }
}
