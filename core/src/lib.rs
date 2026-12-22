pub mod roots;
pub mod cache;
pub mod preview;
use std::{collections::{BinaryHeap, HashSet}, cmp::Reverse, fs, path::{Path, PathBuf}, time::Duration};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind { App, Folder, File, Web }
impl Kind {
    pub fn label(self) -> &'static str { match self { Self::App => "APP", Self::Folder => "DIR", Self::File => "FILE", Self::Web => "WEB" } }
}
#[derive(Clone, Debug)]
pub struct Entry { pub path: PathBuf, pub name: String, pub kind: Kind, folded: String }
impl Entry {
    pub fn new(path: PathBuf, kind: Kind) -> Self {
        let name = if kind == Kind::App { path.file_stem() } else { path.file_name() }
            .unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        let folded = name.to_lowercase();
        Self { path, name, kind, folded }
    }
    pub fn web(title: String, url: String) -> Self {
        Self { path: PathBuf::from(url), folded: title.to_lowercase(), name: title, kind: Kind::Web }
    }
}
#[derive(Clone, Debug)]
pub struct Root { pub path: PathBuf, pub apps: bool }
#[derive(Default)]
pub struct Index { entries: Vec<Entry>, pub skipped: usize, pub capped: bool, cached: bool }
impl Index {
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn from_entries(entries: Vec<Entry>) -> Self { Self { entries, ..Default::default() } }
    pub fn build(roots: &[Root], limit: usize) -> Self {
        Self::build_until(roots, limit, || false).expect("scan is not cancellable")
    }
    pub fn build_until(roots: &[Root], limit: usize, cancelled: impl Fn() -> bool) -> Option<Self> {
        let mut index = Self::default();
        let mut seen = HashSet::new();
        // App roots first so the cap doesn't starve application discovery.
        let mut roots = roots.to_vec(); roots.sort_by_key(|r| !r.apps);
        'roots: for root in roots {
            if !root.path.is_absolute() { index.skipped += 1; continue; }
            let mut stack = vec![root.path];
            while let Some(dir) = stack.pop() {
                if cancelled() { return None; }
                let Ok(meta) = fs::symlink_metadata(&dir) else { index.skipped += 1; continue; };
                if !meta.is_dir() || is_link(&meta) { index.skipped += 1; continue; }
                let Ok(children) = fs::read_dir(&dir) else { index.skipped += 1; continue; };
                for item in children {
                    if cancelled() { return None; }
                    let Ok(item) = item else { index.skipped += 1; continue; };
                    let path = item.path();
                    let Ok(meta) = fs::symlink_metadata(&path) else { index.skipped += 1; continue; };
                    if is_link(&meta) { continue; }
                    if meta.is_dir() && excluded(&path) { continue; }
                    if meta.is_dir() { stack.push(path.clone()); }
                    let kind = if meta.is_dir() { Kind::Folder } else if !meta.is_file() { continue; }
                        else if root.apps && path.extension().is_some_and(|e| e.eq_ignore_ascii_case(std::ffi::OsStr::new("lnk"))) { Kind::App }
                        else if root.apps { continue; } else { Kind::File };
                    if root.apps && kind != Kind::App { continue; }
                    if index.entries.len() >= limit { index.capped = true; break 'roots; }
                    if seen.insert(path.clone()) { index.entries.push(Entry::new(path, kind)); }
                }
            }
        }
        Some(index)
    }
    /// Patch leaf changes; directory moves and uncertain events require a full reconciliation.
    pub fn patch_leaves(&mut self, roots:&[Root], paths:&[PathBuf], limit:usize)->bool{
        if self.cached||self.capped||paths.len()>4096{return false}
        let changes:HashSet<PathBuf>=paths.iter().cloned().collect();
        let mut additions=Vec::new();
        for p in &changes{
            if roots.iter().any(|r|r.path==*p){return false}
            let Some(root)=roots.iter().filter(|r|p.starts_with(&r.path)).max_by_key(|r|r.path.components().count())else{continue};
            if p.ancestors().take_while(|a|*a!=root.path).any(excluded){continue}
            let mut safe=true;for ancestor in p.ancestors().skip(1).take_while(|a|*a!=root.path){
                if !fs::symlink_metadata(ancestor).is_ok_and(|m|m.is_dir()&&!is_link(&m)){safe=false;break}
            }
            if !safe{return false}
            match fs::symlink_metadata(p){
                Ok(m) if m.is_dir()=>return false,
                Ok(m) if m.is_file()&&!is_link(&m)=>{
                    let kind=if root.apps{if p.extension().is_some_and(|e|e.eq_ignore_ascii_case("lnk")){Kind::App}else{continue}}else{Kind::File};
                    additions.push(Entry::new(p.clone(),kind));
                }
                Ok(_)=>{},
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
                Err(_)=>return false,
            }
        }
        // A deletion of an indexed folder or a directory containing indexed descendants is not a leaf event.
        if self.entries.iter().any(|e|(e.kind==Kind::Folder&&changes.contains(&e.path))||e.path.ancestors().skip(1).any(|a|changes.contains(a))){return false}
        self.entries.retain(|e|!changes.contains(&e.path));
        self.entries.extend(additions);
        if self.entries.len()>limit{self.entries.truncate(limit);self.capped=true;return false}
        true
    }
    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        if limit == 0 { return vec![]; }
        let q = Query::parse(query);
        let mut heap: BinaryHeap<Reverse<(i32, Reverse<usize>)>> = BinaryHeap::new();
        for (id, e) in self.entries.iter().enumerate() {
            if let Some(score) = q.score(e) {
                let candidate = (score, Reverse(id));
                if heap.len() < limit { heap.push(Reverse(candidate)); }
                else if heap.peek().is_some_and(|x| candidate > x.0) { heap.pop(); heap.push(Reverse(candidate)); }
            }
        }
        let mut hits: Vec<_> = heap.into_iter().map(|x| x.0).collect();
        hits.sort_unstable_by(|a,b| b.cmp(a));
        hits.into_iter().map(|(_, Reverse(id))| &self.entries[id]).filter(|e|!self.cached||cache::visible(e)).cloned().collect()
    }
}
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; if meta.file_attributes() & 0x400 != 0 { return true; } }
    meta.file_type().is_symlink()
}
fn excluded(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| ["node_modules", ".git", "target", ".venv", "$Recycle.Bin", "System Volume Information"].iter().any(|x| n.eq_ignore_ascii_case(x)))
}
struct Query { terms: Vec<String>, ext: Option<String>, kind: Option<Kind>, path: Option<String> }
impl Query {
    fn parse(query: &str) -> Self {
        let mut q = Self { terms: vec![], ext: None, kind: None, path: None };
        for part in query.to_lowercase().split_whitespace() {
            if let Some(ext) = part.strip_prefix("ext:").filter(|s| !s.is_empty()) { q.ext = Some(ext.trim_start_matches('.').to_owned()); }
            else if let Some(path) = part.strip_prefix("path:").filter(|s| !s.is_empty()) { q.path = Some(path.replace('\\', "/")); }
            else { match part { "app:" => q.kind = Some(Kind::App), "dir:" => q.kind = Some(Kind::Folder), "file:" => q.kind = Some(Kind::File), _ => q.terms.push(part.to_owned()) } }
        } q
    }
    fn score(&self, e: &Entry) -> Option<i32> {
        if self.kind.is_some_and(|k| k != e.kind) { return None; }
        if let Some(ext) = &self.ext { if !e.path.extension().is_some_and(|v| v.eq_ignore_ascii_case(std::ffi::OsStr::new(ext))) { return None; } }
        if let Some(path) = &self.path { if !e.path.to_string_lossy().to_lowercase().replace('\\', "/").contains(path) { return None; } }
        // Empty search lists apps only; an explicit filter can list matching files.
        if self.terms.is_empty() && self.ext.is_none() && self.kind.is_none() && self.path.is_none() && e.kind != Kind::App { return None; }
        let mut score = if e.kind == Kind::App { 25 } else { 0 };
        for term in &self.terms { score += fuzzy(&e.folded, term)?; }
        Some(score)
    }
}
fn fuzzy(name: &str, query: &str) -> Option<i32> {
    if name == query { return Some(1000); }
    if name.starts_with(query) { return Some(800 - (name.len().min(300) as i32)); }
    if let Some(i) = name.find(query) { return Some(600 - i.min(250) as i32); }
    let mut chars = name.chars().enumerate(); let mut last: Option<usize> = None; let mut score = 100i32;
    for c in query.chars() {
        let (i, _) = chars.find(|(_, ch)| *ch == c)?;
        if let Some(prev) = last { let gap: usize = i - prev; score += if gap == 1 { 15 } else { -(gap.min(30) as i32) }; }
        else { score -= i.min(40) as i32; }
        last = Some(i);
    }
    Some(score.max(1))
}
// Keyboard state is only for Ctrl-tap recognition. No text/key history is stored.
#[derive(Default)]
pub struct DoubleCtrl { held: u8, dirty: bool, down: Option<Duration>, last: Option<Duration> }
impl DoubleCtrl {
    pub fn ctrl_down(&mut self, side: u8, now: Duration) {
        if self.held & side != 0 { return; }
        if self.held == 0 { self.dirty = false; self.down = Some(now); }
        else { self.dirty = true; }
        self.held |= side;
    }
    pub fn other_down(&mut self) { self.last = None; if self.held != 0 { self.dirty = true; } }
    pub fn ctrl_up(&mut self, side: u8, now: Duration) -> bool {
        if self.held & side == 0 { return false; }
        self.held &= !side;
        if self.held != 0 { return false; }
        let short = self.down.take().is_some_and(|d| now.saturating_sub(d) <= Duration::from_millis(250));
        if self.dirty || !short { self.last = None; return false; }
        let fire = self.last.is_some_and(|d| now.saturating_sub(d) <= Duration::from_millis(350));
        self.last = if fire { None } else { Some(now) }; fire
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Index { Index::from_entries(vec![Entry::new("C:/project/pingloom.rs".into(), Kind::File), Entry::new("C:/project/pingloom".into(), Kind::Folder), Entry::new("C:/apps/Pingloom.lnk".into(), Kind::App), Entry::new("C:/project/README.md".into(), Kind::File)]) }
    #[test] fn filters_and_ranking() { let i=sample(); assert_eq!(i.search("pingloom", 1)[0].kind, Kind::App); assert_eq!(i.search("ext:rs plm", 8)[0].name,"pingloom.rs"); assert_eq!(i.search("dir: ping", 8).len(), 1); assert!(i.search("no-match",8).is_empty()); assert_eq!(i.search("",8).len(), 1); assert!(i.search("ping",0).is_empty()); }
    #[test] fn ctrl_taps_not_chords() { let mut c=DoubleCtrl::default(); let t=Duration::from_millis; c.ctrl_down(1,t(0)); assert!(!c.ctrl_up(1,t(70))); c.ctrl_down(1,t(150)); assert!(c.ctrl_up(1,t(200))); c.ctrl_down(1,t(300)); c.other_down(); assert!(!c.ctrl_up(1,t(350))); c.ctrl_down(1,t(400)); assert!(!c.ctrl_up(1,t(450))); }
    #[test] fn long_press_rejected() { let mut c=DoubleCtrl::default(); let t=Duration::from_millis; c.ctrl_down(1,t(0)); assert!(!c.ctrl_up(1,t(600))); c.ctrl_down(1,t(650)); assert!(!c.ctrl_up(1,t(690))); }
    #[test] fn path_filter() { let i = sample(); assert_eq!(i.search("path:project ext:rs", 8).len(), 1); assert!(i.search("path:missing", 8).is_empty()); }
    #[test] fn incremental_leaf_updates(){let dir=std::env::temp_dir().join(format!("qf-patch-{}",std::process::id()));fs::create_dir_all(&dir).unwrap();let roots=[Root{path:dir.clone(),apps:false}];let mut i=Index::build(&roots,100);let p=dir.join("new.txt");fs::write(&p,"x").unwrap();assert!(i.patch_leaves(&roots,&[p.clone()],100));assert_eq!(i.search("new",8).len(),1);fs::remove_file(&p).unwrap();assert!(i.patch_leaves(&roots,&[p],100));assert!(i.search("new",8).is_empty());let _=fs::remove_dir_all(dir);}
    #[test] fn scan_skips_excluded_folders_and_links_and_stops_at_the_cap() {
        let dir = std::env::temp_dir().join(format!("qf-scan-{}", std::process::id()));
        for folder in ["node_modules", ".git", "target", ".venv", "keep"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
            fs::write(dir.join(folder).join("inner.txt"), "x").unwrap();
        }
        #[cfg(unix)] std::os::unix::fs::symlink(dir.join("keep"), dir.join("link")).unwrap();
        let roots = [Root { path: dir.clone(), apps: false }];
        let full = Index::build(&roots, 100);
        let capped = Index::build(&roots, 1);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(full.len(), 2, "only keep/ and keep/inner.txt");
        assert!(!full.capped);
        assert!(capped.capped && capped.len() == 1);
    }
    #[test] fn cancelled_scan_never_returns_partial_index() {
        let root = Root { path: std::env::temp_dir(), apps: false };
        assert!(Index::build_until(&[root], 100, || true).is_none());
    }
    #[test] fn unicode() { assert!(fuzzy("tài liệu", "tli").is_some()); assert!(fuzzy("文件报告", "文报").is_some()); }
}
