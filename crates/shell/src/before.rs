//! The first start after Smooth, the program this one was made from: its settings, lists and place are taken over.
use crate::win::{call_at, Call};
use crate::{guard, install};
use smooth_core::store::write_atomic;
use smooth_platform::util;
use std::io::Result;
use std::path::Path;
use std::time::Duration;

const NAME: &str = "Smooth";

/// Does nothing from the second start on. The old folder stays as it is.
pub fn move_in() {
    let new = util::data_dir();
    let old = new.with_file_name(NAME);
    if std::env::var_os("SMOOTH_HOME").is_some() || new.exists() || !old.is_dir() {
        return;
    }
    // Two bars would be in each other's way, and what it knows is complete only when it has ended.
    if let Some(pid) = call_at(&old, Call::Quit) {
        guard::ended(pid, Duration::from_secs(8));
    }
    if let Err(e) = carry(&old, &new) {
        return install::failed(&windows::core::Error::from(e));
    }
    if let Err(e) = install::after(NAME) {
        install::failed(&e);
    }
}

/// All of it or nothing: a folder that is there only in part would be taken for a complete one the next time.
fn carry(old: &Path, new: &Path) -> Result<()> {
    let part = new.with_extension("part");
    if part.exists() {
        std::fs::remove_dir_all(&part)?;
    }
    copy(old, &part)?;
    // The list of what was copied says where its pictures are.
    let list = part.join("stash.json");
    if list.exists() {
        let inside = |p: &Path| format!("{}\\", p.display()).replace('\\', "\\\\");
        let text = std::fs::read_to_string(&list)?.replace(&inside(old), &inside(new));
        write_atomic(&list, text.as_bytes())?;
    }
    std::fs::rename(&part, new)
}
fn copy(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let there = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &there)?;
        } else {
            std::fs::copy(e.path(), there)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_comes_along() {
        let base = std::env::temp_dir().join(format!("smooth-before-{}", std::process::id()));
        let (old, new) = (base.join("Smooth"), base.join("Raseef"));
        let picture = old.join("stash").join("1").join("a.png");
        std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
        std::fs::write(&picture, "picture").unwrap();
        std::fs::write(old.join("config.toml"), "x = 1").unwrap();
        std::fs::write(old.join("stash.json"), serde_json::json!([picture, r"D:\Smooth\b.png"]).to_string()).unwrap();
        // What an attempt that was cut short has left.
        std::fs::create_dir_all(new.with_extension("part").join("rest")).unwrap();

        carry(&old, &new).unwrap();

        let list: Vec<String> = serde_json::from_str(&std::fs::read_to_string(new.join("stash.json")).unwrap()).unwrap();
        assert_eq!(list, [new.join(r"stash\1\a.png").display().to_string(), r"D:\Smooth\b.png".into()]);
        assert_eq!(std::fs::read_to_string(&list[0]).unwrap(), "picture");
        assert_eq!(std::fs::read_to_string(new.join("config.toml")).unwrap(), "x = 1");
        assert!(picture.exists() && !new.join("rest").exists() && !new.with_extension("part").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
