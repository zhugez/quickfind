//! Optional per-user snapshot. Paths are encoded losslessly on Windows; snapshot is never trusted as current filesystem state.
use super::{Entry,Index,Kind,Root,is_link,excluded};
use std::{fs,io::{self,Read,Write,BufReader,BufWriter},path::{Path,PathBuf}};
const MAGIC:&[u8;8]=b"QFIDX001";
const MAX_PATH:usize=131072;
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"Invalid index snapshot")}
fn write_u32(w:&mut impl Write,n:usize)->io::Result<()>{w.write_all(&u32::try_from(n).map_err(|_|invalid())?.to_le_bytes())}
fn read_u32(r:&mut impl Read)->io::Result<usize>{let mut b=[0;4];r.read_exact(&mut b)?;Ok(u32::from_le_bytes(b)as usize)}
#[cfg(windows)]
fn encode(p:&Path)->Vec<u8>{use std::os::windows::ffi::OsStrExt;p.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()}
#[cfg(windows)]
fn decode(b:Vec<u8>)->io::Result<PathBuf>{use std::os::windows::ffi::OsStringExt;if b.len()%2!=0{return Err(invalid())}let wide:Vec<_>=b.chunks_exact(2).map(|c|u16::from_le_bytes([c[0],c[1]])).collect();Ok(std::ffi::OsString::from_wide(&wide).into())}
#[cfg(unix)]
fn encode(p:&Path)->Vec<u8>{use std::os::unix::ffi::OsStrExt;p.as_os_str().as_bytes().to_vec()}
#[cfg(unix)]
fn decode(b:Vec<u8>)->io::Result<PathBuf>{use std::os::unix::ffi::OsStringExt;Ok(std::ffi::OsString::from_vec(b).into())}
fn put_path(w:&mut impl Write,p:&Path)->io::Result<()>{let b=encode(p);if b.len()>MAX_PATH{return Err(invalid())}write_u32(w,b.len())?;w.write_all(&b)}
fn get_path(r:&mut impl Read)->io::Result<PathBuf>{let n=read_u32(r)?;if n>MAX_PATH{return Err(invalid())}let mut b=vec![0;n];r.read_exact(&mut b)?;decode(b)}
fn byte(r:&mut impl Read)->io::Result<u8>{let mut b=[0];r.read_exact(&mut b)?;Ok(b[0])}
/// Per-user data file. The directory keeps its pre-rename name so existing settings survive.
pub fn data_file(name:&str)->Option<PathBuf>{Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("QuickFind").join(name))}
pub fn location()->Option<PathBuf>{data_file("index-v1.bin")}
pub fn save(path:&Path,roots:&[Root],index:&Index)->io::Result<()>{
    fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
    let tmp=path.with_extension("tmp");
    let mut w=BufWriter::new(fs::File::create(&tmp)?);
    w.write_all(MAGIC)?;write_u32(&mut w,roots.len())?;
    for root in roots{put_path(&mut w,&root.path)?;w.write_all(&[root.apps as u8])?;}
    write_u32(&mut w,index.entries.len())?;write_u32(&mut w,index.skipped)?;w.write_all(&[index.capped as u8])?;
    for e in &index.entries{put_path(&mut w,&e.path)?;w.write_all(&[match e.kind{Kind::File=>0,Kind::Folder=>1,Kind::App=>2,Kind::Web=>return Err(invalid())}])?;}
    w.flush()?;w.get_ref().sync_all()?;drop(w);fs::rename(tmp,path)
}
pub fn load(path:&Path,roots:&[Root],limit:usize)->io::Result<Index>{
    let file=fs::File::open(path)?;
    if file.metadata()?.len()>512*1024*1024{return Err(invalid())}
    let mut r=BufReader::new(file);let mut magic=[0;8];r.read_exact(&mut magic)?;
    if &magic!=MAGIC||read_u32(&mut r)?!=roots.len(){return Err(invalid())}
    for root in roots{if get_path(&mut r)?!=root.path||byte(&mut r)?!=root.apps as u8{return Err(invalid())}}
    let n=read_u32(&mut r)?;if n>limit{return Err(invalid())}
    let skipped=read_u32(&mut r)?;let capped=byte(&mut r)?!=0;
    let mut entries=Vec::with_capacity(n);
    for _ in 0..n{
        let path=get_path(&mut r)?;let kind=match byte(&mut r)?{0=>Kind::File,1=>Kind::Folder,2=>Kind::App,_=>return Err(invalid())};
        // Reject paths outside the configured scope, including lexical parent traversal.
        if path.components().any(|p|matches!(p,std::path::Component::ParentDir|std::path::Component::CurDir))||!roots.iter().any(|root|path.starts_with(&root.path)&&path!=root.path){return Err(invalid())}
        entries.push(Entry::new(path,kind));
    }
    if r.read(&mut [0])?!=0{return Err(invalid())}
    let mut index=Index::from_entries(entries);index.skipped=skipped;index.capped=capped;index.cached=true;Ok(index)
}
// Validate cached hits before disclosure. Do not follow reparse points or excluded ancestors.
pub(crate) fn visible(e:&Entry)->bool{
    let Ok(m)=fs::symlink_metadata(&e.path)else{return false};
    if is_link(&m)||match e.kind{Kind::Folder=>!m.is_dir(),Kind::File|Kind::App=>!m.is_file(),Kind::Web=>true}{return false}
    let mut parents=e.path.ancestors().skip(1);
    if let Some(parent)=parents.next(){if fs::read_dir(parent).is_err(){return false}let Ok(m)=fs::symlink_metadata(parent)else{return false};if is_link(&m)||excluded(parent){return false}}
    for p in parents{let Ok(m)=fs::symlink_metadata(p)else{return false};if is_link(&m)||excluded(p){return false}}
    true
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn roundtrip_and_scope(){
        let dir=std::env::temp_dir().join(format!("quickfind-cache-test-{}",std::process::id()));fs::create_dir_all(&dir).unwrap();
        let roots=[Root{path:dir.clone(),apps:false}];let file=dir.join("tài liệu.txt");fs::write(&file,"hello").unwrap();
        let idx=Index::from_entries(vec![Entry::new(file.clone(),Kind::File)]);let p=dir.join("cache.bin");
        save(&p,&roots,&idx).unwrap();let loaded=load(&p,&roots,10).unwrap();assert_eq!(loaded.search("tài",1)[0].path,file);
        fs::remove_file(&file).unwrap();assert!(loaded.search("tài",1).is_empty());assert!(load(&p,&[],10).is_err());let _=fs::remove_dir_all(dir);
    }
}
