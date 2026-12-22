use crate::native;
use quickfind_core::{Entry, Kind};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Target {
    File(PathBuf),
    Directory(PathBuf),
    Shortcut(PathBuf),
    WebUrl(String),
}

impl Target {
    pub fn from_entry(entry: &Entry) -> Self {
        match entry.kind {
            Kind::File => Self::File(entry.path.clone()),
            Kind::Folder => Self::Directory(entry.path.clone()),
            Kind::App => Self::Shortcut(entry.path.clone()),
            Kind::Web => Self::WebUrl(entry.path.to_string_lossy().into_owned()),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File(path) | Self::Directory(path) | Self::Shortcut(path) => Some(path),
            Self::WebUrl(_) => None,
        }
    }

    pub fn working_directory(&self) -> Option<&Path> {
        match self {
            Self::Directory(path) => Some(path),
            Self::File(path) | Self::Shortcut(path) => path.parent(),
            Self::WebUrl(_) => None,
        }
    }

    pub fn copy_value(&self) -> String {
        match self {
            Self::WebUrl(url) => url.clone(),
            _ => self
                .path()
                .expect("local target has a path")
                .to_string_lossy()
                .into_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Open,
    Reveal,
    CopyPath,
    CopyName,
    CopyParent,
    Terminal,
    Editor,
    PiAgent,
}

const LOCAL_ACTIONS: [Action; 8] = [
    Action::Open,
    Action::Reveal,
    Action::CopyPath,
    Action::CopyName,
    Action::CopyParent,
    Action::Terminal,
    Action::Editor,
    Action::PiAgent,
];
const WEB_ACTIONS: [Action; 2] = [Action::Open, Action::CopyPath];

pub(crate) fn safe_agent_command(value: &str) -> bool {
    value
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub(crate) fn safe_batch_path(path: &Path) -> bool {
    !path
        .to_string_lossy()
        .chars()
        .any(|c| "&|<>^%!()\"\r\n".contains(c))
}

pub fn available(target: &Target) -> Vec<Action> {
    let candidates: &[Action] = match target {
        Target::WebUrl(_) => &WEB_ACTIONS,
        _ => &LOCAL_ACTIONS,
    };
    candidates
        .iter()
        .copied()
        .filter(|action| match action {
            Action::CopyName => target.path().and_then(Path::file_name).is_some(),
            Action::CopyParent => target.path().and_then(Path::parent).is_some(),
            Action::Terminal | Action::Editor | Action::PiAgent => {
                target.working_directory().is_some()
            }
            _ => true,
        })
        .collect()
}

impl Action {
    pub fn label(self, target: &Target) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Reveal => "Reveal in Explorer",
            Self::CopyPath if matches!(target, Target::WebUrl(_)) => "Copy URL",
            Self::CopyPath => "Copy path",
            Self::CopyName if matches!(target, Target::Directory(_)) => "Copy folder name",
            Self::CopyName => "Copy filename",
            Self::CopyParent => "Copy parent folder",
            Self::Terminal => "Open Terminal",
            Self::Editor => "Open in Editor",
            Self::PiAgent => "Open with Pi Agent",
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum Outcome {
    Started,
    Copied(String),
}

pub fn execute(action: Action, target: &Target) -> Result<Outcome, String> {
    if !available(target).contains(&action) {
        return Err("This action is not available for this item.".into());
    }
    match action {
        Action::CopyPath => Ok(Outcome::Copied(target.copy_value())),
        Action::CopyName => target
            .path()
            .and_then(Path::file_name)
            .map(|name| Outcome::Copied(name.to_string_lossy().into_owned()))
            .ok_or_else(|| "This item has no filename.".into()),
        Action::CopyParent => target
            .path()
            .and_then(Path::parent)
            .map(|path| Outcome::Copied(path.to_string_lossy().into_owned()))
            .ok_or_else(|| "This item has no parent folder.".into()),
        Action::Open => {
            match target {
                Target::WebUrl(url) => native::open_web(url)?,
                _ => native::open(target.path().expect("local target has a path"))?,
            }
            Ok(Outcome::Started)
        }
        Action::Reveal => {
            native::reveal(target.path().expect("Reveal only applies to local items"))?;
            Ok(Outcome::Started)
        }
        Action::Terminal => {
            native::open_terminal(
                target
                    .working_directory()
                    .expect("Terminal only applies to local items"),
            )?;
            Ok(Outcome::Started)
        }
        Action::Editor => {
            native::open_editor(
                target.path().expect("Editor only applies to local items"),
                target
                    .working_directory()
                    .expect("Editor only applies to local items"),
            )?;
            Ok(Outcome::Started)
        }
        Action::PiAgent => {
            native::open_pi_agent(
                target
                    .working_directory()
                    .expect("Pi Agent only applies to local items"),
            )?;
            Ok(Outcome::Started)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_only_offers_actions_for_the_target_type() {
        let web = Target::WebUrl("https://example.test".into());
        assert_eq!(available(&web), &[Action::Open, Action::CopyPath]);

        let file = Target::File(PathBuf::from("C:/work/file.txt"));
        assert_eq!(available(&file), &LOCAL_ACTIONS);
        assert!(!available(&web).contains(&Action::Reveal));
    }

    #[test]
    fn pi_command_name_rejects_paths_and_shell_syntax() {
        assert!(safe_agent_command("pi.cmd"));
        assert!(!safe_agent_command(r"C:\tools\pi.cmd"));
        assert!(!safe_agent_command("pi & calc"));
        assert!(!safe_agent_command(""));
        assert!(!safe_agent_command(".."));
        assert!(!safe_agent_command("-pi"));
        assert!(safe_batch_path(Path::new("C:/Tools/Pi Agent/pi.cmd")));
        assert!(!safe_batch_path(Path::new("C:/Tools/a&b/pi.cmd")));
        assert!(!safe_batch_path(Path::new("C:/Tools/%TEMP%/pi.cmd")));
    }

    #[test]
    fn clipboard_actions_preserve_literal_text_and_roots_have_no_name_or_parent() {
        let target = Target::File(PathBuf::from("C:/work/Tổng hợp & 100%.txt"));
        assert_eq!(
            execute(Action::CopyName, &target),
            Ok(Outcome::Copied("Tổng hợp & 100%.txt".into()))
        );
        assert_eq!(
            execute(Action::CopyParent, &target),
            Ok(Outcome::Copied("C:/work".into()))
        );
        let root = Target::Directory(
            std::env::temp_dir()
                .ancestors()
                .last()
                .unwrap()
                .to_path_buf(),
        );
        assert!(!available(&root).contains(&Action::CopyName));
        assert!(!available(&root).contains(&Action::CopyParent));
        assert!(execute(
            Action::Terminal,
            &Target::WebUrl("https://example.test".into())
        )
        .is_err());
    }

    #[test]
    fn targets_keep_paths_typed_and_choose_their_working_directory() {
        let file = Entry::new(PathBuf::from("C:/work/file.txt"), Kind::File);
        let target = Target::from_entry(&file);
        assert_eq!(target, Target::File(PathBuf::from("C:/work/file.txt")));
        assert_eq!(target.working_directory(), Some(Path::new("C:/work")));
        assert_eq!(target.copy_value(), "C:/work/file.txt");
    }
}
