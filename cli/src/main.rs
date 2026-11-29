//! Standalone local search. No GUI or network calls.
use quickfind_core::{Index,roots::{self,Options}};
fn main(){
    let mut o=Options::default();let mut json=false;let mut limit=20usize;let mut q=Vec::new();let mut args=std::env::args_os().skip(1);
    while let Some(a)=args.next(){
        if a=="--help"||a=="-h"{println!("quickfind-cli [--root PATH] [--all-drives] [--wsl DISTRO] [--limit N] [--json] QUERY");return;}
        else if a=="--root"{o.roots.push(args.next().unwrap_or_else(||fail("--root needs PATH")).into());}
        else if a=="--all-drives"{o.all_drives=true;}
        else if a=="--wsl"{o.wsl.push(args.next().and_then(|s|s.into_string().ok()).unwrap_or_else(||fail("--wsl needs DISTRO")));}
        else if a=="--json"{json=true;}
        else if a=="--limit"{limit=args.next().and_then(|s|s.into_string().ok()).and_then(|s|s.parse().ok()).filter(|n|(1..=1000).contains(n)).unwrap_or_else(||fail("--limit must be 1–1000"));}
        else{q.push(a.into_string().unwrap_or_else(|_|fail("Invalid Unicode query")));}
    }
    let index=Index::build(&roots::roots(&o),if o.all_drives{2_000_000}else{250_000});let hits=index.search(&q.join(" "),limit);
    if json{let results:Vec<_>=hits.iter().map(|e|serde_json::json!({"name":e.name,"path":e.path.to_string_lossy(),"kind":e.kind.label()})).collect();println!("{}",serde_json::json!({"indexed":index.len(),"capped":index.capped,"skipped":index.skipped,"results":results}));}
    else{for e in hits{println!("{}",e.path.display());}}
}
fn fail<T>(s:&str)->T{eprintln!("{s}");std::process::exit(2)}
