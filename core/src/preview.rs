//! Bounded, explicit metadata/text preview. Never executes a file or renders active content.
use std::{fs,io::{self,Read},path::Path};
pub fn read(path:&Path)->io::Result<String>{
    let m=fs::symlink_metadata(path)?;
    if super::is_link(&m){return Err(io::Error::new(io::ErrorKind::PermissionDenied,"Reparse points are not previewed"))}
    if m.is_dir(){return Ok("Folder".into())}
    if !m.is_file(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"Not a regular file"))}
    let mut out=format!("{} bytes",m.len());
    let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
    if ["txt","md","rs","py","js","ts","json","toml","yaml","yml","csv","log","ini","xml","html","css","sql","go","c","cpp","h"].contains(&ext.as_str()){
        let mut bytes=Vec::new();fs::File::open(path)?.take(4096).read_to_end(&mut bytes)?;
        if !bytes.contains(&0){out.push_str("\n\n");out.extend(String::from_utf8_lossy(&bytes).chars().filter(|c|!c.is_control()||*c=='\n'||*c=='\t').take(1600));}
    }
    Ok(out)
}
