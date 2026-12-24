//! Fynix semantic tokens and persisted Catppuccin appearance.
use gpui::{App, Window, rgb};
use gpui_component::{Theme, ThemeMode};
use std::{fs, path::PathBuf, sync::OnceLock};

pub fn brand_tokens() -> &'static serde_json::Value {
    static TOKENS: OnceLock<serde_json::Value> = OnceLock::new();
    TOKENS.get_or_init(|| serde_json::from_str(include_str!("../assets/brand/tokens.json"))
        .expect("valid embedded Fynix tokens"))
}

fn luminance(color: u32) -> f64 {
    [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|&(shift, weight)| {
        let value = ((color >> shift) & 255) as f64 / 255.;
        weight * if value <= 0.04045 { value / 12.92 }
            else { ((value + 0.055) / 1.055).powf(2.4) }
    }).sum()
}

fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn readable_muted(muted: u32, text: u32, backgrounds: [u32; 3]) -> u32 {
    // Keep the brand token wherever it meets AA; otherwise move it toward the text tone.
    (0..=4).map(|step| [0, 8, 16].iter().fold(0, |color, &shift| {
        let a = (muted >> shift) & 255;
        let b = (text >> shift) & 255;
        color | (((a * (4 - step) + b * step + 2) / 4) << shift)
    })).find(|&color| backgrounds.iter().all(|&bg| contrast(color, bg) >= 4.5))
      .unwrap_or(text)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub enum Flavor { Latte, Frappe, Macchiato, #[default] Mocha }
#[derive(Clone,Copy)]
pub struct Palette { pub base:u32,pub mantle:u32,pub surface:u32,pub surface1:u32,pub text:u32,pub subtext:u32,pub accent:u32,pub red:u32 }
pub const ACCENTS:[(&str,[u32;4]);14]=[
    ("Rosewater",[0xdc8a78,0xf2d5cf,0xf4dbd6,0xf5e0dc]),
    ("Flamingo",[0xdd7878,0xeebebe,0xf0c6c6,0xf2cdcd]),
    ("Pink",[0xea76cb,0xf4b8e4,0xf5bde6,0xf5c2e7]),
    ("Mauve",[0x8839ef,0xca9ee6,0xc6a0f6,0xcba6f7]),
    ("Red",[0xd20f39,0xe78284,0xed8796,0xf38ba8]),
    ("Maroon",[0xe64553,0xea999c,0xee99a0,0xeba0ac]),
    ("Peach",[0xfe640b,0xef9f76,0xf5a97f,0xfab387]),
    ("Yellow",[0xdf8e1d,0xe5c890,0xeed49f,0xf9e2af]),
    ("Green",[0x40a02b,0xa6d189,0xa6da95,0xa6e3a1]),
    ("Teal",[0x179299,0x81c8be,0x8bd5ca,0x94e2d5]),
    ("Sky",[0x04a5e5,0x99d1db,0x91d7e3,0x89dceb]),
    ("Sapphire",[0x209fb5,0x85c1dc,0x7dc4e4,0x74c7ec]),
    ("Blue",[0x1e66f5,0x8caaee,0x8aadf4,0x89b4fa]),
    ("Lavender",[0x7287fd,0xbabbf1,0xb7bdf8,0xb4befe]),
];
pub const DEFAULT_ACCENT:usize=3; // Mauve from the Fynix brand kit.
pub fn load_accent()->usize {
    accent_path().and_then(|p|fs::read_to_string(p).ok()).and_then(|s|s.trim().parse::<usize>().ok()).filter(|i|*i<ACCENTS.len()).unwrap_or(DEFAULT_ACCENT)
}
pub fn save_accent(index:usize)->Result<(),String>{
    if index>=ACCENTS.len(){return Err("Invalid accent.".into());}
    let p=accent_path().ok_or("Settings directory unavailable.")?;
    fs::create_dir_all(p.parent().ok_or("Invalid settings path.")?).map_err(|_|"Could not create settings directory.")?;
    let tmp=p.with_extension("tmp");
    fs::write(&tmp,index.to_string()).map_err(|_|"Could not save accent.")?;
    fs::rename(tmp,p).map_err(|_|"Could not replace accent.")?;
    Ok(())
}
fn accent_path()->Option<PathBuf>{quickfind_core::cache::data_file("accent.txt")}
impl Flavor {
    pub fn accent(self,index:usize)->u32{
        let column=match self{Self::Latte=>0,Self::Frappe=>1,Self::Macchiato=>2,Self::Mocha=>3};
        if index == DEFAULT_ACCENT { self.palette().accent } else { ACCENTS[index.min(ACCENTS.len()-1)].1[column] }
    }
    pub const ALL:[Self;4]=[Self::Latte,Self::Frappe,Self::Macchiato,Self::Mocha];
    pub fn name(self)->&'static str { match self { Self::Latte=>"Latte",Self::Frappe=>"Frappé",Self::Macchiato=>"Macchiato",Self::Mocha=>"Mocha" } }
    pub fn key(self)->&'static str { match self { Self::Latte=>"latte",Self::Frappe=>"frappe",Self::Macchiato=>"macchiato",Self::Mocha=>"mocha" } }
    pub fn palette(self) -> Palette {
        static PALETTES: OnceLock<[Palette; 4]> = OnceLock::new();
        PALETTES.get_or_init(|| Self::ALL.map(|flavor| {
            let data = &brand_tokens()["themes"][flavor.key()];
            let token = |key: &str| {
                let value = data[key].as_str().and_then(|s| s.strip_prefix('#'))
                    .filter(|s| s.len() == 6).and_then(|s| u32::from_str_radix(s, 16).ok());
                value.unwrap_or_else(|| panic!("Invalid Fynix token {}.{key}", flavor.key()))
            };
            let mantle = [0xe6e9ef, 0x292c3c, 0x1e2030, 0x181825][flavor as usize];
            let (base, surface, text) = (token("base"), token("surface"), token("text"));
            let row = if flavor == Self::Latte { mantle } else { surface };
            Palette {
                base, mantle, surface, text,
                surface1: token("border"), accent: token("primary"), red: token("error"),
                subtext: readable_muted(token("muted"), text, [base, mantle, row]),
            }
        }))[self as usize]
    }
    pub fn load()->Self { path().and_then(|p|fs::read_to_string(p).ok()).and_then(|s|Self::ALL.into_iter().find(|v|v.key()==s.trim())).unwrap_or_default() }
    pub fn save(self)->Result<(),String>{
        let p=path().ok_or("Settings directory unavailable.")?;
        fs::create_dir_all(p.parent().ok_or("Invalid settings path.")?).map_err(|_|"Could not create settings directory.")?;
        let tmp=p.with_extension("tmp");
        fs::write(&tmp,self.key()).map_err(|_|"Could not save appearance.")?;
        fs::rename(tmp,p).map_err(|_|"Could not replace appearance.")?;
        Ok(())
    }
    pub fn apply(self,accent:usize,window:Option<&mut Window>,cx:&mut App){
        Theme::change(if self==Self::Latte{ThemeMode::Light}else{ThemeMode::Dark},window,cx);
        let p=self.palette();
        #[cfg(windows)]
        let (ui, paths) = {
            static FONTS: OnceLock<(&'static str, &'static str)> = OnceLock::new();
            *FONTS.get_or_init(|| {
                let fonts = &brand_tokens()["typography"];
                let families = cx.text_system().all_font_names();
                let available = |name: &&str| families.iter().any(|family| family == name);
                let ui = [fonts["ui"].as_str().expect("Fynix UI font"), "Segoe UI Variable Text",
                          "Segoe UI Variable", fonts["fallback"].as_str().expect("Fynix fallback font")]
                    .into_iter().find(available).unwrap_or(".SystemUIFont");
                let mono = fonts["mono"].as_str().expect("Fynix mono font");
                (ui, if available(&mono) { mono } else { ui })
            })
        };
        let theme=Theme::global_mut(cx);
        #[cfg(windows)]
        {
            theme.font_family = ui.into();
            theme.mono_font_family = paths.into();
        }
        theme.colors.background=rgb(p.base).into();
        theme.colors.foreground=rgb(p.text).into();
        theme.colors.muted_foreground=rgb(p.subtext).into();
        theme.colors.border=rgb(p.surface1).into();
        theme.colors.input=rgb(p.surface).into();
        theme.colors.primary=rgb(self.accent(accent)).into();
        theme.colors.ring=rgb(self.accent(accent)).into();
    }
}
fn path()->Option<PathBuf>{quickfind_core::cache::data_file("appearance.txt")}
#[cfg(test)] mod tests {
    use super::*;
    #[test]
    fn persisted_files_keep_their_locations() {
        assert!(path().unwrap().ends_with("QuickFind/appearance.txt"));
        assert!(accent_path().unwrap().ends_with("QuickFind/accent.txt"));
        assert!(quickfind_core::cache::location().unwrap().ends_with("QuickFind/index-v1.bin"));
    }
    #[test]
    fn brand_palettes_preserve_roles_and_text_contrast() {
        assert_eq!(Flavor::default().key(), brand_tokens()["defaultTheme"]);
        assert_eq!(Flavor::Mocha.palette().accent, 0xcba6f7);
        let unique: std::collections::HashSet<_> = Flavor::ALL.iter().map(|f| f.palette().base).collect();
        assert_eq!(unique.len(), 4);
        for flavor in Flavor::ALL {
            let p = flavor.palette();
            let row = if flavor == Flavor::Latte { p.mantle } else { p.surface };
            for bg in [p.base, p.mantle, row] {
                assert!(contrast(p.subtext, bg) >= 4.5, "{}", flavor.key());
            }
            assert!(contrast(p.red, p.base) >= 4.5, "{}", flavor.key());
        }
    }
}
