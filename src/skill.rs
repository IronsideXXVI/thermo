//! The agent skill that comes with Thermo, installed where coding agents look for skills.

use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

pub const TEXT: &str = include_str!("../skills/thermo/SKILL.md");

/// How to tell our own file from someone else's skill of the same name.
const OURS: &str = "\nname: thermo\n";

fn home() -> Result<PathBuf, String> {
    let dirs = directories::BaseDirs::new().ok_or("Can’t find your home folder.")?;
    Ok(dirs.home_dir().to_path_buf())
}

pub fn install() -> Result<String, String> {
    install_in(&home()?)
}

pub fn uninstall() -> Result<String, String> {
    uninstall_in(&home()?)
}

fn folder(home: &Path) -> PathBuf {
    home.join(".agents/skills/thermo")
}

fn link(home: &Path) -> PathBuf {
    home.join(".claude/skills/thermo")
}

fn explain(path: &Path) -> impl Fn(io::Error) -> String {
    move |err| format!("Can’t change {}: {err}", path.display())
}

/// Refuses to touch a skill that isn't ours.
fn check_ours(file: &Path) -> Result<(), String> {
    match fs::read_to_string(file) {
        Ok(text) if !text.contains(OURS) => Err(format!(
            "{} is a different skill, so it was left alone.",
            file.display()
        )),
        _ => Ok(()),
    }
}

fn install_in(home: &Path) -> Result<String, String> {
    let (folder, link) = (folder(home), link(home));
    let file = folder.join("SKILL.md");
    check_ours(&file)?;
    fs::create_dir_all(&folder).map_err(explain(&folder))?;
    fs::write(&file, TEXT).map_err(explain(&file))?;
    let mut text = format!("Installed the Thermo skill in {}.", folder.display());

    // Claude Code keeps its own folder of skills; other agents share the one above.
    if home.join(".claude").is_dir() {
        if link.symlink_metadata().is_err() {
            let skills = home.join(".claude/skills");
            fs::create_dir_all(&skills).map_err(explain(&skills))?;
            symlink("../../.agents/skills/thermo", &link).map_err(explain(&link))?;
        }
        text += &if same(&link, &folder) {
            format!("\nLinked it in {}.", link.display())
        } else {
            format!(
                "\n{} is something else, so it was left alone.",
                link.display()
            )
        };
    }
    Ok(text + "\nAgents pick it up in their next session.")
}

fn uninstall_in(home: &Path) -> Result<String, String> {
    let (folder, link) = (folder(home), link(home));
    let file = folder.join("SKILL.md");
    if !file.exists() {
        return Ok("The Thermo skill isn’t installed.".to_string());
    }
    check_ours(&file)?;
    if link.is_symlink() && same(&link, &folder) {
        fs::remove_file(&link).map_err(explain(&link))?;
    }
    fs::remove_file(&file).map_err(explain(&file))?;
    // Stays if the user keeps something of their own in it.
    let _ = fs::remove_dir(&folder);
    Ok("Removed the Thermo skill.".to_string())
}

fn same(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_updates_and_removes_only_itself() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        fs::create_dir(home.join(".claude")).unwrap();
        install_in(home).unwrap();
        // Again, as an update would.
        fs::write(folder(home).join("SKILL.md"), "---\nname: thermo\n---\nold").unwrap();
        install_in(home).unwrap();
        assert_eq!(
            fs::read_to_string(link(home).join("SKILL.md")).unwrap(),
            TEXT
        );

        uninstall_in(home).unwrap();
        assert!(!folder(home).exists());
        assert!(link(home).symlink_metadata().is_err());
        assert!(home.join(".agents/skills").is_dir());
    }

    #[test]
    fn leaves_another_skill_of_that_name_alone() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let file = folder(home).join("SKILL.md");
        fs::create_dir_all(folder(home)).unwrap();
        fs::write(&file, "---\nname: thermodynamics\n---\n").unwrap();
        assert!(install_in(home).is_err());
        assert!(uninstall_in(home).is_err());
        assert!(file.exists());
    }

    #[test]
    fn does_not_create_a_claude_folder_for_people_without_one() {
        let home = tempfile::tempdir().unwrap();
        install_in(home.path()).unwrap();
        assert!(!home.path().join(".claude").exists());
    }

    #[test]
    fn has_the_header_agents_read() {
        assert!(TEXT.starts_with("---\nname: thermo\ndescription: "));
        assert!(TEXT.contains(OURS));
    }
}
