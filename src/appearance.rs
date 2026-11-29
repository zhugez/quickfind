//! Catppuccin semantic tokens. Mocha is the default; Latte is the light option.
use gpui::{App, Window, rgb};
use gpui_component::{Theme, ThemeMode};
use std::{fs,path::PathBuf};
#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub enum Flavor { Latte, Frappe, Macchiato, #[default] Mocha }
#[derive(Clone,Copy)]
pub struct Palette { pub base:u32,pub mantle:u32,pub surface:u32,pub surface1:u32,pub text:u32,pub subtext:u32,pub accent:u32,pub red:u32 }
impl Flavor {
    pub const ALL:[Self;4]=[Self::Latte,Self::Frappe,Self::Macchiato,Self::Mocha];
    pub fn name(self)->&'static str { match self { Self::Latte=>"Latte",Self::Frappe=>"Frappé",Self::Macchiato=>"Macchiato",Self::Mocha=>"Mocha" } }
    pub fn key(self)->&'static str { match self { Self::Latte=>"latte",Self::Frappe=>"frappe",Self::Macchiato=>"macchiato",Self::Mocha=>"mocha" } }
    pub fn palette(self)->Palette { match self {
        Self::Latte=>Palette{base:0xeff1f5,mantle:0xe6e9ef,surface:0xccd0da,surface1:0xbcc0cc,text:0x4c4f69,subtext:0x5c5f77,accent:0x1e66f5,red:0xd20f39},
        Self::Frappe=>Palette{base:0x303446,mantle:0x292c3c,surface:0x414559,surface1:0x51576d,text:0xc6d0f5,subtext:0xb5bfe2,accent:0x8caaee,red:0xe78284},
        Self::Macchiato=>Palette{base:0x24273a,mantle:0x1e2030,surface:0x363a4f,surface1:0x494d64,text:0xcad3f5,subtext:0xb8c0e0,accent:0x8aadf4,red:0xed8796},
        Self::Mocha=>Palette{base:0x1e1e2e,mantle:0x181825,surface:0x313244,surface1:0x45475a,text:0xcdd6f4,subtext:0xbac2de,accent:0x89b4fa,red:0xf38ba8},
    }}
    pub fn load()->Self { path().and_then(|p|fs::read_to_string(p).ok()).and_then(|s|Self::ALL.into_iter().find(|v|v.key()==s.trim())).unwrap_or_default() }
    pub fn save(self)->Result<(),String>{
        let p=path().ok_or("Settings directory unavailable.")?;
        fs::create_dir_all(p.parent().ok_or("Invalid settings path.")?).map_err(|_|"Could not create settings directory.")?;
        let tmp=p.with_extension("tmp");
        fs::write(&tmp,self.key()).map_err(|_|"Could not save appearance.")?;
        fs::rename(tmp,p).map_err(|_|"Could not replace appearance.")?;
        Ok(())
    }
    pub fn apply(self,window:Option<&mut Window>,cx:&mut App){
        Theme::change(if self==Self::Latte{ThemeMode::Light}else{ThemeMode::Dark},window,cx);
        let p=self.palette();
        let theme=Theme::global_mut(cx);
        theme.colors.background=rgb(p.base).into();
        theme.colors.foreground=rgb(p.text).into();
        theme.colors.muted_foreground=rgb(p.subtext).into();
        theme.colors.border=rgb(p.surface1).into();
        theme.colors.input=rgb(p.surface).into();
        theme.colors.primary=rgb(p.accent).into();
        theme.colors.ring=rgb(p.accent).into();
    }
}
fn path()->Option<PathBuf>{Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("QuickFind").join("appearance.txt"))}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn all_flavors_distinct(){assert_eq!(Flavor::default(),Flavor::Mocha);let unique:std::collections::HashSet<_>=Flavor::ALL.iter().map(|f|f.palette().base).collect();assert_eq!(unique.len(),4);}
}
