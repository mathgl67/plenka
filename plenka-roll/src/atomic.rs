// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Files written whole or not at all: into a temporary file next to them,
//! renamed over them once complete. A crash, a full disk or an error on the
//! way leaves the file that was there as it was, and no partial one.

use anyhow::{Context, Result};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The end of the temporary files' names: not one the roll's scans have.
const PART: &str = ".part";

/// Whether the file must be on the disk before it takes its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durable {
    /// Settings, scans: what cannot be made again.
    Disk,
    /// What an export makes again: left to the system. A link to a file is
    /// then replaced, not followed: one in a roll received from someone may
    /// lead anywhere.
    Later,
}

/// The temporary file, removed when dropped (once renamed, there is none).
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Write `path` by `fill`, whole or not at all. A link is followed: the file
/// it points to is replaced (but see [`Durable::Later`]). What is not a file (`/dev/stdout`) is written
/// straight to; a read-only file is refused.
pub fn write_with(path: &Path, sync: Durable, fill: impl FnOnce(&mut BufWriter<File>) -> Result<()>) -> Result<()> {
    let create = || format!("create {}", path.display());
    let replaced = sync == Durable::Later && path.is_symlink() && path.is_file();
    let target = path.canonicalize().ok().filter(|_| !replaced).unwrap_or_else(|| path.to_path_buf());
    let old = std::fs::metadata(&target).ok().filter(|_| !replaced);
    if old.as_ref().is_some_and(|m| !m.is_file()) {
        let mut w = BufWriter::new(File::create(&target).with_context(create)?);
        fill(&mut w)?;
        return w.flush().with_context(|| format!("write {}", path.display()));
    }
    if old.is_some() {
        // Not replaced where it could not be written.
        File::options().write(true).open(&target).with_context(create)?;
    }
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let name = target.file_name().with_context(create)?.to_string_lossy().into_owned();
    // A new file always: one there, or a link (in a folder others write
    // to), is neither followed nor written over.
    let (part, file) = loop {
        let path = target.with_file_name(format!(".{name}.{}-{}{PART}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        match File::create_new(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(create),
            Ok(f) => break (Part(path), f),
        }
    };
    let mut w = BufWriter::new(file);
    let write = || format!("write {}", path.display());
    fill(&mut w).with_context(write)?;
    let file = w.into_inner().map_err(|e| e.into_error()).with_context(write)?;
    if let Some(m) = old {
        file.set_permissions(m.permissions()).with_context(write)?;
    }
    if sync == Durable::Disk {
        file.sync_all().with_context(write)?;
    }
    // Closed first: Windows does not rename an open file.
    drop(file);
    std::fs::rename(&part.0, &target).with_context(write)
}

/// Write `bytes` to `path`, whole or not at all, on the disk when done.
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    write_with(path, Durable::Disk, |w| Ok(w.write_all(bytes.as_ref())?))
}

/// [`write`] for a roll's own `path`, its settings or information. A link is
/// followed to a file of the same name (one shared by several rolls), else
/// refused: a roll received from someone may hold links to anything.
pub fn write_in_roll(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    if path.is_symlink() && path.canonicalize().map_or(true, |t| t.file_name() != path.file_name()) {
        anyhow::bail!("{}: a link to a file of another name; not written (replace the link by the file)", path.display());
    }
    write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tmp_dir;

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn written_whole_or_left_as_it_was() {
        let d = tmp_dir("atomic");
        let path = d.join("01.tiff");
        // Fails half-way: no file, then the old one kept; nothing left over.
        let half = |w: &mut BufWriter<File>| {
            w.write_all(&[7; 100_000])?;
            // Meanwhile, no scan is seen in the folder.
            assert!(crate::files::roll_scans(&d).iter().all(|(_, p)| *p == path));
            anyhow::bail!("disk full")
        };
        let e = write_with(&path, Durable::Later, half).unwrap_err();
        assert!(format!("{e:#}").contains("disk full") && format!("{e:#}").contains("01.tiff"), "{e:#}");
        assert!(names(&d).is_empty());
        write(&path, "old").unwrap();
        write_with(&path, Durable::Later, half).unwrap_err();
        assert_eq!((std::fs::read_to_string(&path).unwrap().as_str(), names(&d).len()), ("old", 1));
        write(&path, "new").unwrap();
        assert_eq!((std::fs::read_to_string(&path).unwrap().as_str(), names(&d).len()), ("new", 1));
        assert!(write(&d.join("none/x"), "x").unwrap_err().to_string().starts_with("create "));
    }

    /// Files with the names of the next temporary ones are left alone.
    #[cfg(unix)]
    #[test]
    fn a_temporary_name_taken_is_passed_over() {
        let d = tmp_dir("atomic-taken");
        let other = d.join("other");
        write(&other, "kept").unwrap();
        // The other tests count too: many names on.
        let taken: Vec<PathBuf> = (0..2000).map(|n| d.join(format!(".01.tiff.{}-{n}{PART}", std::process::id()))).collect();
        taken.iter().for_each(|p| std::os::unix::fs::symlink(&other, p).unwrap());
        write(&d.join("01.tiff"), "new").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("01.tiff")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "kept");
        assert!(taken.iter().all(|p| p.is_symlink()));
    }

    #[cfg(unix)]
    #[test]
    fn links_permissions_and_devices() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let d = tmp_dir("atomic-unix");
        let (file, link) = (d.join("real.toml"), d.join("link.toml"));
        write(&file, "a").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&file, &link).unwrap();
        write(&link, "b").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink(), "the link stays");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "b");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        write(Path::new("/dev/null"), "x").unwrap();
        // What an export makes again: the link replaced, its file left.
        write_with(&link, Durable::Later, |w| Ok(w.write_all(b"c")?)).unwrap();
        assert!(!link.is_symlink() && std::fs::read_to_string(&link).unwrap() == "c");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "b");
        write_with(Path::new("/dev/null"), Durable::Later, |w| Ok(w.write_all(b"x")?)).unwrap();
    }

    /// A roll's settings: a link to those of another roll is followed, not
    /// one to another file.
    #[cfg(unix)]
    #[test]
    fn a_roll_s_own_files_are_not_written_elsewhere() {
        use std::os::unix::fs::symlink;
        let d = tmp_dir("atomic-roll");
        std::fs::create_dir(d.join("shared")).unwrap();
        let (shared, other) = (d.join("shared/plenka.toml"), d.join("other"));
        write(&shared, "a").unwrap();
        write(&other, "kept").unwrap();
        let path = d.join("plenka.toml");
        symlink(&shared, &path).unwrap();
        write_in_roll(&path, "b").unwrap();
        assert!(path.is_symlink() && std::fs::read_to_string(&shared).unwrap() == "b");
        for to in [other.clone(), d.join("nothing")] {
            std::fs::remove_file(&path).unwrap();
            symlink(&to, &path).unwrap();
            assert!(write_in_roll(&path, "c").unwrap_err().to_string().contains("a link"));
        }
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "kept");
        assert!(!d.join("nothing").exists());
    }
}
