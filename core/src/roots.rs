//! Common desktop and CLI search scope. Full drives and WSL are opt-in.
use crate::Root;
use std::{ffi::OsString,path::PathBuf};
#[derive(Default)]
pub struct Options { pub roots:Vec<PathBuf>,pub all_drives:bool,pub wsl:Vec<String>,pub context:bool }
impl Options {
    /// Index cap for this scope.
    pub fn limit(&self)->usize{if self.all_drives{2_000_000}else{250_000}}
}
pub fn parse(args:impl IntoIterator<Item=OsString>)->Options{
    let mut o=Options::default();let mut args=args.into_iter();
    while let Some(a)=args.next(){
        if a=="--root"{if let Some(p)=args.next(){o.roots.push(p.into());}}
        else if a=="--context"{o.context=true;}
        else if a=="--all-drives"{o.all_drives=true;}
        else if a=="--wsl"{if let Some(d)=args.next().and_then(|s|s.into_string().ok()){o.wsl.push(d);}}
    }
    o
}
pub fn roots(o:&Options)->Vec<Root>{
    if o.context { return o.roots.iter().filter(|p|p.is_absolute()).map(|p|Root{path:p.clone(),apps:false}).collect(); }
    let mut paths=o.roots.clone();
    if o.all_drives{paths.extend(fixed_drives());}
    if paths.is_empty()&&!o.all_drives{
        if let Some(home)=std::env::var_os("USERPROFILE"){
            for n in ["Desktop","Documents","Downloads","Pictures","Projects","source","OneDrive"]{
                let p=PathBuf::from(&home).join(n);if p.is_dir(){paths.push(p);}
            }
        }
    }
    #[cfg(windows)]
    for d in &o.wsl{
        if !d.is_empty()&&d!="."&&d!=".."&&d.chars().all(|c|c.is_alphanumeric()||matches!(c,'-'|'_'|'.')){
            paths.push(PathBuf::from(format!(r"\\wsl.localhost\{d}\home")));
        }
    }
    let mut seen=std::collections::HashSet::new();let mut out=Vec::new();
    for k in ["APPDATA","PROGRAMDATA"]{
        if let Some(base)=std::env::var_os(k){
            let p=PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs");
            if p.is_dir()&&seen.insert(p.clone()){out.push(Root{path:p,apps:true});}
        }
    }
    for p in paths{if p.is_absolute()&&seen.insert(p.clone()){out.push(Root{path:p,apps:false});}}
    out
}
#[cfg(windows)]
fn fixed_drives()->Vec<PathBuf>{
    use windows_sys::Win32::Storage::FileSystem::{GetLogicalDrives,GetDriveTypeW};
    let mask=unsafe{GetLogicalDrives()};
    (0..26).filter_map(|i|{
        if mask&(1u32<<i)==0{return None;}
        let s=format!("{}:\\",(b'A'+i as u8)as char);
        let w:Vec<u16>=s.encode_utf16().chain(Some(0)).collect();
        (unsafe{GetDriveTypeW(w.as_ptr())}==3).then(||PathBuf::from(s))
    }).collect()
}
#[cfg(not(windows))]
fn fixed_drives()->Vec<PathBuf>{vec![]}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn parse_options(){
        let o=parse(["--root","D:\\Dev","--all-drives","--wsl","Ubuntu"].into_iter().map(OsString::from));
        assert_eq!(o.roots.len(),1);assert!(o.all_drives);assert_eq!(o.wsl,vec!["Ubuntu".to_string()]);
        assert_eq!(o.limit(),2_000_000);
    }
    #[test]fn wide_scopes_are_opt_in(){
        let o=parse([]);
        assert!(!o.all_drives&&!o.context&&o.wsl.is_empty()&&o.roots.is_empty());
        assert_eq!(o.limit(),250_000);
    }
}
