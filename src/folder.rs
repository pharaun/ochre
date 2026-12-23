use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use uuid::Uuid;

use unicode_normalization::UnicodeNormalization;

use walkdir::DirEntry;
use walkdir::WalkDir;

const STALE: &str = "stale Pos: its root was removed";

// TODO: update this to persist it to a `.ochre-root` and use that
// - This is to make it easier to track each root if a disk is mounted in a different location
// - This is because in osx the disk uuid is not stable with network filesystem/etc due to best effort
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RootId(Uuid);

impl RootId {
    pub fn generate() -> Self {
        Self(Uuid::new_v4())
    }

    #[cfg(test)]
    pub const fn for_test(n: u128) -> Self {
        Self(Uuid::from_u128(n))
    }
}

#[derive(Debug)]
struct Folder {
    rel_path: PathBuf,
    depth: usize,
    // Index of parent folder (in the Vec<Folder>)
    parent: Option<usize>,
    // This is slightly tricky:
    // - End points to the next folder if you do not descend into a folder
    // - Ie if its `a/a1`, `a/a2` the `a1` will point to `a2` since there's no children
    // - Ie if its `a/a1`, `a/a1/deep`, `a/a2`, the `a1` will point to `a2` since its the next
    // sibling folder
    // - If there is no more sibling folder it will point to the next parent folder.
    //
    // 0 root          ┐ 6
    // 1   a           │ ┐ 5
    // 2     a1        │ │ ] 3
    // 3     a2        │ │ ┐ 5
    // 4       deep    │ ┘ ┘ ] 5
    // 5   b           ┘ ] 6
    //
    end: usize,
}

impl Folder {
    fn root() -> Self {
        Self {
            rel_path: PathBuf::new(),
            depth: 0,
            parent: None,
            end: 1,
        }
    }
}

#[derive(Debug)]
pub struct Scan {
    folders: Vec<Folder>,
    pub errors: Vec<walkdir::Error>,
}

// Slow on network drives: background thread pool this
pub fn scan(root: &Path) -> io::Result<Scan> {
    std::fs::read_dir(root)?;

    let mut folders = vec![Folder::root()];
    let mut errors = Vec::new();
    let mut ancestors = vec![0];

    // We drop all files in the Walk, so don't bother to use the nice sort for files
    let dir_sort = |a: &DirEntry, b: &DirEntry| -> Ordering {
        match (a.file_type().is_dir(), b.file_type().is_dir()) {
            (true, true) => by_name(a.file_name(), b.file_name()),
            (a_dir, b_dir) => b_dir.cmp(&a_dir),
        }
    };
    let entries = WalkDir::new(root)
        .min_depth(1)
        .sort_by(dir_sort)
        .into_iter()
        .filter_entry(|e| e.file_type().is_dir() && !e.is_hidden());

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) if err.depth() == 0 => return Err(err.into()),
            Err(err) => {
                // If we get an error, check if the root is still readable, if not the drive has vanished
                std::fs::read_dir(root)?;
                errors.push(err);
                continue;
            }
        };

        let i = folders.len();
        ancestors.truncate(entry.depth());

        // Edit parent folders to update their end index since we are still
        // iterating through their descendant folders
        for &a in &ancestors {
            folders[a].end = i + 1;
        }
        folders.push(Folder {
            rel_path: entry
                .path()
                .strip_prefix(root)
                .expect("walk stays inside root")
                .to_owned(),
            depth: entry.depth(),
            parent: ancestors.last().copied(),
            // There's nothing inside this folder yet, we will update it if it turns out that we do
            // have something inside it.
            end: i + 1,
        });
        ancestors.push(i);
    }
    Ok(Scan { folders, errors })
}

// On linux the filename can be different encoding or binary:
// - This assumes utf8 strings, i'm not sure how to handle this
// - But since this is only used to sort directories, leave it be for now
fn by_name(a: &OsStr, b: &OsStr) -> Ordering {
    let key = |name: &OsStr| {
        name.to_string_lossy()
            .nfkd()
            .collect::<String>()
            .to_lowercase()
    };
    alphanumeric_sort::compare_str(key(a), key(b)).then_with(|| a.cmp(b))
}

// TODO: probs want a few more state - for more accurate reporting
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootStatus {
    Scanning,
    Online,
    Offline,
}

#[derive(Debug)]
struct Root {
    id: RootId,
    path: PathBuf,
    status: RootStatus,
    folders: Vec<Folder>,
    // Tracks the open folder on the ui
    open: HashSet<PathBuf>,
}

// Cheap runtime pointer, this is not safe to persist.
// Use `FolderTree.location()` if you need a safe to persist pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    root: RootId,
    folder: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Default)]
pub struct FolderTree {
    roots: Vec<Root>,
    selected: Option<Pos>,
}

impl FolderTree {
    // ---- Roots ----

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    // Check if the root Path/Id is already present, and if so, do nothing.
    // Once added, this will only have the root folder, the descendants will arrive
    // with a later scan via `set_folders` on the root.
    pub fn add_root(&mut self, id: RootId, path: PathBuf) -> bool {
        if self.roots.iter().any(|r| r.id == id || r.path == path) {
            return false;
        }
        self.roots.push(Root {
            id,
            path,
            status: RootStatus::Scanning,
            folders: vec![Folder::root()],
            open: HashSet::new(),
        });
        true
    }

    // Update the root with its descendants, if root is missing, quietly drop
    pub fn set_folders(&mut self, id: RootId, scan: Scan) {
        let Some(root) = self.roots.iter_mut().find(|r| r.id == id) else {
            return;
        };

        // Update the Selected pointer if its the same RootId, if the folder it is
        // pointing at is missing, move up to its parent, and repeat.
        if let Some(sel) = self.selected.filter(|s| s.root == id) {
            let folder = root.folders[sel.folder]
                .rel_path
                .ancestors()
                .find_map(|p| scan.folders.iter().position(|f| f.rel_path == p));
            self.selected = folder.map(|folder| Pos { root: id, folder });
        }
        root.folders = scan.folders;
        root.status = RootStatus::Online;
    }

    pub fn set_offline(&mut self, id: RootId) {
        if let Some(root) = self.roots.iter_mut().find(|r| r.id == id) {
            root.status = RootStatus::Offline;
        }
    }

    pub fn remove_root(&mut self, id: RootId) {
        self.roots.retain(|r| r.id != id);
        self.selected = self.selected.filter(|s| s.root != id);
    }

    // ---- Ui view of the FolderTree ----

    pub fn rows(&self) -> Vec<Pos> {
        let mut rows = Vec::new();
        for (root, r) in self.roots.iter().enumerate() {
            let mut i = 0;
            while i < r.folders.len() {
                rows.push(Pos {
                    root: r.id,
                    folder: i,
                });
                // Check if this folder is open, if so, descend,
                // otherwise jump to next sibling or parent folder
                i = if r.open.contains(&r.folders[i].rel_path) {
                    i + 1
                } else {
                    r.folders[i].end
                };
            }
        }
        rows
    }

    // Ui name so lossy utf8 conversion is ok here
    pub fn name(&self, pos: Pos) -> Cow<'_, str> {
        let root = self.root(pos);
        let own = self.folder(pos).rel_path.file_name();

        match own.or(root.path.file_name()) {
            Some(name) => name.to_string_lossy(),
            None => root.path.to_string_lossy(),
        }
    }

    pub fn depth(&self, pos: Pos) -> usize {
        self.folder(pos).depth
    }

    pub fn has_children(&self, pos: Pos) -> bool {
        self.folder(pos).end > pos.folder + 1
    }

    pub fn parent(&self, pos: Pos) -> Option<Pos> {
        self.folder(pos).parent.map(|folder| Pos { folder, ..pos })
    }

    pub fn is_last_child(&self, pos: Pos) -> bool {
        // When parent `end` and the last direct child of the parent `end` is the same
        // it is indeed the last child
        self.parent(pos)
            .is_some_and(|p| self.folder(p).end == self.folder(pos).end)
    }

    pub fn is_open(&self, pos: Pos) -> bool {
        self.has_children(pos) && self.root(pos).open.contains(&self.folder(pos).rel_path)
    }

    pub fn status(&self, pos: Pos) -> RootStatus {
        self.root(pos).status
    }

    pub fn full_path(&self, pos: Pos) -> PathBuf {
        let rel = &self.folder(pos).rel_path;
        let root = &self.root(pos).path;
        if rel.as_os_str().is_empty() {
            root.clone()
        } else {
            root.join(rel)
        }
    }

    pub fn location(&self, pos: Pos) -> (RootId, &Path) {
        (pos.root, &self.folder(pos).rel_path)
    }

    pub fn find(&self, id: RootId, rel_path: &Path) -> Option<Pos> {
        let root = self.roots.iter().find(|r| r.id == id)?;
        let folder = root.folders.iter().position(|f| f.rel_path == rel_path)?;
        Some(Pos { root: id, folder })
    }

    // TODO: Delete this?
    pub fn selected(&self) -> Option<Pos> {
        self.selected
    }

    // ---- Navigation of the tree ----

    pub fn select(&mut self, pos: Pos) {
        self.selected = Some(pos);
    }

    pub fn set_open(&mut self, pos: Pos, open: bool) {
        // TODO: make this function failable instead
        let root = self
            .roots
            .iter_mut()
            .find(|r| r.id == pos.root)
            .expect(STALE);
        let path = &root.folders[pos.folder].rel_path;

        if open {
            root.open.insert(path.clone());
        } else {
            root.open.remove(path);
        }

        // If the selection was on a descendant of a folder that got closed, move it to that folder
        if let Some(s) = self.selected {
            let inside = pos.folder < s.folder && s.folder < self.folder(pos).end;
            if !open && s.root == pos.root && inside {
                self.selected = Some(pos);
            }
        }
    }

    // For a given position, open all direct ancestors
    pub fn reveal(&mut self, pos: Pos) {
        let mut folder = pos;
        while let Some(parent) = self.parent(folder) {
            self.set_open(parent, true);
            folder = parent;
        }
        self.selected = Some(pos);
    }

    pub fn navigate(&mut self, nav: Nav) {
        let Some(sel) = self.selected else {
            self.selected = self.rows().first().copied();
            return;
        };

        match nav {
            Nav::Up | Nav::Down => {
                let rows = self.rows();
                let Some(i) = rows.iter().position(|&p| p == sel) else {
                    return;
                };
                let next = if nav == Nav::Up {
                    i.checked_sub(1)
                } else {
                    Some(i + 1)
                };
                if let Some(&pos) = next.and_then(|n| rows.get(n)) {
                    self.selected = Some(pos);
                }
            }

            Nav::Right if !self.has_children(sel) => (),
            Nav::Right if !self.is_open(sel) => self.set_open(sel, true),
            Nav::Right => {
                self.selected = Some(Pos {
                    folder: sel.folder + 1,
                    ..sel
                })
            }

            Nav::Left if self.is_open(sel) => self.set_open(sel, false),
            Nav::Left => {
                if let Some(folder) = self.folder(sel).parent {
                    self.selected = Some(Pos { folder, ..sel });
                }
            }
        }
    }

    fn folder(&self, pos: Pos) -> &Folder {
        &self.root(pos).folders[pos.folder]
    }

    fn root(&self, pos: Pos) -> &Root {
        // TODO: make this failable
        self.roots.iter().find(|r| r.id == pos.root).expect(STALE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    const ID: RootId = RootId::for_test(1);

    struct Disk(TempDir);

    impl Disk {
        fn new(dirs: &[&str]) -> Self {
            let tmp = tempfile::tempdir().unwrap();
            for d in dirs {
                fs::create_dir_all(tmp.path().join(d)).unwrap();
            }
            Disk(tmp)
        }

        fn path(&self) -> &Path {
            self.0.path()
        }

        fn load(&self, tree: &mut FolderTree, id: RootId) {
            tree.add_root(id, self.path().to_owned());
            tree.set_folders(id, scan(self.path()).unwrap());
        }

        fn file(&self, path: &str, content: &str) {
            fs::write(self.path().join(path), content).unwrap();
        }

        fn dir(&self, path: &str) {
            fs::create_dir_all(self.path().join(path)).unwrap();
        }

        fn dir_del(&self, path: &str, all: bool) {
            if all {
                fs::remove_dir_all(self.path().join(path)).unwrap();
            } else {
                fs::remove_dir(self.path().join(path)).unwrap();
            }
        }
    }

    fn names(t: &FolderTree) -> Vec<String> {
        t.rows()
            .iter()
            .map(|&p| t.location(p).1.display().to_string())
            .collect()
    }

    fn sel(t: &FolderTree) -> String {
        t.location(t.selected().unwrap()).1.display().to_string()
    }

    fn at(t: &FolderTree, p: &str) -> Pos {
        t.find(ID, Path::new(p)).unwrap()
    }

    #[test]
    fn test_scan_correct_parent_end_ordering() {
        let d = Disk::new(&["a/a1", "a/a2/deep", "b", ".ochre-trash/x"]);
        d.file("a/pic.jpg", "");

        assert_eq!(
            scan(d.path())
                .unwrap()
                .folders
                .iter()
                .map(|f| (f.rel_path.to_str().unwrap(), f.depth, f.parent, f.end))
                .collect::<Vec<_>>(),
            [
                ("", 0, None, 6),
                ("a", 1, Some(0), 5),
                ("a/a1", 2, Some(1), 3),
                ("a/a2", 2, Some(1), 5),
                ("a/a2/deep", 3, Some(3), 5),
                ("b", 1, Some(0), 6),
            ]
        );
    }

    #[test]
    fn test_navigation() {
        let mut t = FolderTree::default();

        let d = Disk::new(&["a/a1", "b"]);
        d.load(&mut t, ID);

        for (nav, want, rows) in [
            (Nav::Down, "", 1),   // Root
            (Nav::Right, "", 3),  // open, stay
            (Nav::Right, "a", 3), // first child
            (Nav::Right, "a", 4), // open, stay
            (Nav::Right, "a/a1", 4),
            (Nav::Right, "a/a1", 4), // no subfolders, nothing
            (Nav::Down, "b", 4),
            (Nav::Down, "b", 4), // last row
            (Nav::Up, "a/a1", 4),
            (Nav::Left, "a", 4), // to parent
            (Nav::Left, "a", 3), // close, stay
            (Nav::Left, "", 3),
            (Nav::Left, "", 1),
            (Nav::Left, "", 1),
        ] {
            t.navigate(nav);
            assert_eq!((sel(&t).as_str(), t.rows().len()), (want, rows), "{nav:?}");
        }
    }

    #[test]
    fn test_last_children() {
        let mut t = FolderTree::default();

        let d = Disk::new(&["a/a1", "a/a2/deep", "b"]);
        d.load(&mut t, ID);

        let last = ["", "a", "a/a1", "a/a2", "a/a2/deep", "b"].map(|p| t.is_last_child(at(&t, p)));
        assert_eq!(last, [false, false, false, true, true, true]);
        assert_eq!(t.parent(at(&t, "a/a2")), Some(at(&t, "a")));
        assert_eq!(t.parent(at(&t, "")), None);
    }

    #[test]
    fn test_closing_moves_to_parent() {
        let mut t = FolderTree::default();

        let d = Disk::new(&["a/a1", "b"]);
        d.load(&mut t, ID);

        t.reveal(at(&t, "a/a1"));
        assert_eq!(names(&t), ["", "a", "a/a1", "b"]);

        t.set_open(at(&t, "a"), false);
        assert_eq!(sel(&t), "a");

        t.select(at(&t, "b"));
        t.set_open(at(&t, "a"), false);
        assert_eq!(sel(&t), "b");
    }

    #[test]
    fn test_refresh_retain_open_and_selection() {
        let mut t = FolderTree::default();

        let d = Disk::new(&["a/a2/deep", "b"]);
        d.load(&mut t, ID);

        t.reveal(at(&t, "a/a2/deep"));
        d.dir("0new");
        d.load(&mut t, ID);
        assert_eq!(names(&t), ["", "0new", "a", "a/a2", "a/a2/deep", "b"]);
        assert_eq!(sel(&t), "a/a2/deep");

        d.dir_del("a/a2", true);
        d.load(&mut t, ID);
        assert_eq!(sel(&t), "a");
        assert_eq!(names(&t), ["", "0new", "a", "b"]);
    }

    #[test]
    fn test_root_ids_invariants() {
        let mut t = FolderTree::default();

        let (d1, d2) = (Disk::new(&["x"]), Disk::new(&["y"]));

        let (one, two) = (RootId::generate(), RootId::generate());
        assert_ne!(one, two);

        assert!(t.add_root(one, d1.path().to_owned()));
        assert!(
            !t.add_root(RootId::generate(), d1.path().to_owned()),
            "same path twice"
        );
        assert!(!t.add_root(one, d2.path().to_owned()), "same id twice");
        assert_eq!(t.rows().len(), 1);

        // Removing one root does not screw the second
        d2.load(&mut t, two);
        let y = t.find(two, Path::new("y")).unwrap();
        t.reveal(y);
        t.remove_root(one);
        assert_eq!((t.name(y).as_ref(), t.selected()), ("y", Some(y)));
    }
}
