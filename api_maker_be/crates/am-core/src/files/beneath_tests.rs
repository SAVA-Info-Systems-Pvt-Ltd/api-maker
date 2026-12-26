//! A folder other programs write to : what is reached in it, and what never is.

use std::io::Read as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::*;

/// A folder of a test with `inside`, and beside it what nobody may reach.
fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().expect("a folder");
    let (inside, outside) = (root.path().join("inside"), root.path().join("outside"));
    std::fs::create_dir_all(inside.join("reports/2026")).expect("folders");
    std::fs::create_dir_all(&outside).expect("a folder");
    std::fs::write(inside.join("a.txt"), "a").expect("a file");
    std::fs::write(inside.join("reports/2026/q3.pdf"), "q3").expect("a file");
    std::fs::write(outside.join("secret.txt"), "secret").expect("a file");
    (root, inside, outside)
}

fn text_of(thing: Thing) -> String {
    let Thing::File(mut file, about) = thing else { panic!("no file : {thing:?}") };
    let mut text = String::new();
    file.read_to_string(&mut text).expect("read");
    assert_eq!(about.length, text.len() as u64);
    text
}

/// What a path gives : the text of a file, or why there is none.
fn said(folder: &Folder, path: &str) -> String {
    match folder.at(Path::new(path)) {
        Ok(thing @ Thing::File(..)) => text_of(thing),
        Ok(Thing::Folder(..)) => "a folder".to_owned(),
        Ok(Thing::Link(..)) => "a link".to_owned(),
        Err(Lost::Outside) => "outside".to_owned(),
        Err(lost) if lost.is_nothing() => "nothing".to_owned(),
        Err(Lost::Said(error)) => format!("{:?}", error.kind()),
    }
}

#[test]
fn a_path_is_followed_as_far_as_it_stays_in_the_folder() {
    let (_root, inside, _outside) = folders();
    let folder = Folder::of(&inside).expect("the folder");
    assert_eq!(said(&folder, "a.txt"), "a");
    assert_eq!(said(&folder, "reports/2026/q3.pdf"), "q3");
    assert_eq!(said(&folder, "reports/../a.txt"), "a");
    assert_eq!(said(&folder, "./reports/./2026/../2026/q3.pdf"), "q3");
    for path in ["", ".", "reports", "reports/2026", "reports/.."] {
        assert_eq!(said(&folder, path), "a folder", "{path:?}");
    }
    assert_eq!(said(&folder, "none.txt"), "nothing");
    assert_eq!(said(&folder, "none/a.txt"), "nothing");
    for path in ["..", "../outside/secret.txt", "reports/../../outside/secret.txt", "/etc/passwd"] {
        assert_eq!(said(&folder, path), "outside", "{path:?}");
    }
    assert!(Folder::of(&inside.join("none")).is_err() && Folder::of(&inside.join("a.txt")).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_is_followed_only_where_it_stays_in_the_folder() {
    use std::os::unix::fs::symlink;

    let (_root, inside, outside) = folders();
    symlink("reports/2026", inside.join("newest")).expect("a link");
    symlink("newest/q3.pdf", inside.join("q3")).expect("a link");
    symlink("../../a.txt", inside.join("reports/2026/up")).expect("a link");
    symlink(outside.join("secret.txt"), inside.join("whole")).expect("a link");
    symlink("../outside/secret.txt", inside.join("over")).expect("a link");
    symlink("../../../outside", inside.join("reports/2026/out")).expect("a link");
    symlink("round", inside.join("round")).expect("a link");
    symlink("nowhere", inside.join("dangling")).expect("a link");
    let folder = Folder::of(&inside).expect("the folder");
    assert_eq!(said(&folder, "newest/q3.pdf"), "q3");
    assert_eq!(said(&folder, "q3"), "q3");
    assert_eq!(said(&folder, "reports/2026/up"), "a");
    for path in ["whole", "over", "reports/2026/out/secret.txt", "newest/out/secret.txt", "reports/2026/out"] {
        assert_eq!(said(&folder, path), "outside", "{path}");
    }
    assert_eq!(said(&folder, "dangling"), "nothing");
    assert!(matches!(folder.at(Path::new("round")), Err(Lost::Said(_))), "a link which leads to itself");
    // By its name in the folder a link is a link.
    let link = folder.thing(OsStr::new("whole")).expect("a look").expect("something");
    assert!(matches!(&link, Thing::Link(to, _) if *to == outside.join("secret.txt")), "{link:?}");
}

#[cfg(unix)]
#[test]
fn what_is_neither_a_file_nor_a_folder_is_not_there() {
    let (_root, inside, _outside) = folders();
    // A pipe nobody writes to : who opens it to read waits for ever.
    assert!(std::process::Command::new("mkfifo").arg(inside.join("pipe")).status().expect("mkfifo").success());
    let socket = std::os::unix::net::UnixListener::bind(inside.join("s")).expect("a socket");
    let folder = Folder::of(&inside).expect("the folder");
    assert_eq!(said(&folder, "pipe"), "nothing");
    assert_eq!(said(&folder, "s"), "nothing");
    assert!(folder.thing(OsStr::new("pipe")).expect("a look").is_none());
    drop(socket);
    // They are removed as anything else.
    folder.remove(Path::new("pipe")).expect("removed");
    folder.remove(Path::new("s")).expect("removed");
    assert!(!inside.join("pipe").exists() && !inside.join("s").exists());
}

#[test]
fn a_file_is_put_in_its_place_and_nowhere_else() {
    let (_root, inside, outside) = folders();
    let folder = Folder::of(&inside).expect("the folder");
    let write = |name: &str| {
        use std::io::Write as _;
        folder.new_file(name).expect("a new file").write_all(name.as_bytes()).expect("written");
    };
    write("one.part");
    // A name something has already is no new file.
    assert_eq!(folder.new_file("one.part").expect_err("taken").kind(), io::ErrorKind::AlreadyExists);
    folder.takes(Path::new("new/deep/one.pdf")).expect("a place");
    assert!(inside.join("new/deep").is_dir());
    folder.place("one.part", Path::new("new/deep/one.pdf")).expect("placed");
    assert_eq!(said(&folder, "new/deep/one.pdf"), "one.part");
    assert_eq!(said(&folder, "one.part"), "nothing");
    // In the place of a file which is there, never of a folder.
    write("two.part");
    folder.place("two.part", Path::new("new/deep/one.pdf")).expect("placed");
    assert_eq!(said(&folder, "new/deep/one.pdf"), "two.part");
    write("three.part");
    let refused = |path: &str| match folder.place("three.part", Path::new(path)) {
        Err(Lost::Outside) => "outside".to_owned(),
        Err(Lost::Said(error)) => format!("{:?}", error.kind()),
        Ok(()) => "placed".to_owned(),
    };
    assert_eq!(refused("new/deep"), "AlreadyExists");
    assert_eq!(refused("../outside/three.pdf"), "outside");
    assert_eq!(refused("/etc/three.pdf"), "outside");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, inside.join("way")).expect("a link");
        std::os::unix::fs::symlink(outside.join("secret.txt"), inside.join("link")).expect("a link");
        assert_eq!(refused("way/three.pdf"), "outside");
        // A link at the place itself is no file : nothing is written through it, and it is not put away either.
        assert_eq!(refused("link"), "AlreadyExists");
        assert!(folder.new_file("link").is_err());
    }
    assert_eq!(std::fs::read(outside.join("secret.txt")).expect("kept"), b"secret");
    assert_eq!(std::fs::read_dir(&outside).expect("the folder").count(), 1);
}

#[test]
fn what_is_removed_is_in_the_folder() {
    let (_root, inside, outside) = folders();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, inside.join("way")).expect("a link");
        std::os::unix::fs::symlink(&outside, inside.join("reports/way")).expect("a link");
    }
    let folder = Folder::of(&inside).expect("the folder");
    // Nothing there is no error, and the folder itself stays.
    folder.remove(Path::new("none")).expect("nothing to do");
    folder.remove(Path::new("none/deeper")).expect("nothing to do");
    folder.remove(Path::new("")).expect("nothing to do");
    assert!(inside.join("a.txt").exists());
    #[cfg(unix)]
    {
        assert!(matches!(folder.remove(Path::new("way/secret.txt")), Err(Lost::Outside)));
        // A link goes, what it leads to stays. So it is for one which is in a folder which goes.
        folder.remove(Path::new("way")).expect("removed");
        assert!(std::fs::symlink_metadata(inside.join("way")).is_err());
    }
    assert!(matches!(folder.remove(Path::new("../outside")), Err(Lost::Outside)));
    folder.remove(Path::new("reports")).expect("removed");
    folder.remove(Path::new("a.txt")).expect("removed");
    assert_eq!(folder.names().expect("the names"), Vec::<OsString>::new());
    assert_eq!(std::fs::read(outside.join("secret.txt")).expect("kept"), b"secret");
}

/// Folders in one another, far more than a path of the system holds, as code makes them which goes into each.
#[cfg(unix)]
fn deep(inside: &Path, count: usize) {
    use rustix::fs::{Mode, OFlags, mkdirat, openat};
    let mut here = std::os::fd::OwnedFd::from(std::fs::File::open(inside).expect("the folder"));
    for _ in 0..count {
        mkdirat(&here, "d", Mode::from_raw_mode(0o755)).expect("a folder");
        here = openat(&here, "d", OFlags::RDONLY | OFlags::DIRECTORY, Mode::empty()).expect("the folder");
    }
    rustix::fs::openat(&here, "end.txt", OFlags::CREATE | OFlags::WRONLY, Mode::from_raw_mode(0o644)).expect("a file");
}

#[cfg(unix)]
#[test]
fn folders_as_deep_as_code_makes_them_are_removed_and_swept() {
    let (_root, inside, _outside) = folders();
    let folder = Folder::of(&inside).expect("the folder");
    deep(&inside, 3000);
    folder.remove(Path::new("d")).expect("removed");
    assert_eq!(folder.names().expect("the names"), ["a.txt", "reports"]);

    // The upkeep takes some of them with each of its rounds, and the rest of the folder with the first one.
    deep(&inside, 1000);
    let later = SystemTime::now() + Duration::from_secs(3600);
    let mut rounds = 0;
    while !folder.names().expect("the names").is_empty() {
        folder.sweep(Duration::from_secs(1800), later, &|_| false);
        assert!(!inside.join("a.txt").exists() && !inside.join("reports").exists());
        rounds += 1;
        assert!(rounds < 20, "{:?}", folder.names());
    }
}

#[test]
fn old_files_go_with_the_folders_they_leave_empty() {
    let root = tempfile::tempdir().expect("a folder");
    let root = root.path();
    let old = root.join("a").join("old.txt");
    let new = root.join("b").join("new.txt");
    std::fs::create_dir_all(old.parent().expect("a folder")).expect("folders");
    std::fs::create_dir_all(new.parent().expect("a folder")).expect("folders");
    for folder in ["empty", "kept/empty", "kept-too"] {
        std::fs::create_dir_all(root.join(folder)).expect("an empty folder");
    }
    std::fs::write(&old, "old").expect("a file");
    std::fs::write(&new, "new").expect("a file");
    std::fs::write(root.join("kept/old.txt"), "old").expect("a file");
    // An hour from now, every file is older than half an hour but the one written later.
    let later = SystemTime::now() + Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&new).expect("open").set_modified(later).expect("a time");
    let folder = Folder::of(root).expect("the folder");
    folder.sweep(Duration::from_secs(1800), later, &|name| name.to_str().is_some_and(|name| name.starts_with("kept")));
    assert!(!old.exists() && !root.join("a").exists(), "the old file and its folder");
    assert!(new.exists(), "the new file");
    assert!(!root.join("empty").exists(), "an empty folder");
    // A folder which stays is emptied, and is the same folder.
    assert_eq!(std::fs::read_dir(root.join("kept")).expect("kept").count(), 0);
    assert!(root.join("kept-too").is_dir());
    assert!(root.exists(), "the folder itself stays");
}

#[cfg(unix)]
#[test]
fn a_sweep_removes_links_and_never_what_they_lead_to() {
    let (_root, inside, outside) = folders();
    std::os::unix::fs::symlink(&outside, inside.join("way")).expect("a link");
    std::os::unix::fs::symlink("nowhere", inside.join("dangling")).expect("a link");
    let later = SystemTime::now() + Duration::from_secs(3600);
    let folder = Folder::of(&inside).expect("the folder");
    folder.sweep(Duration::from_secs(1800), later, &|_| false);
    assert_eq!(folder.names().expect("the names"), Vec::<OsString>::new());
    assert_eq!(std::fs::read(outside.join("secret.txt")).expect("kept"), b"secret");
}

/// Code which swaps what is under a name as fast as it can, while the server reads and removes under that name : it gets
/// what is in its folder, or nothing, and never a file from outside of it.
#[cfg(unix)]
#[test]
fn what_is_swapped_while_it_is_read_leads_nowhere_else() {
    use std::os::unix::fs::symlink;

    let (_root, inside, outside) = folders();
    std::fs::create_dir_all(inside.join("mine")).expect("a folder");
    std::fs::write(inside.join("mine/secret.txt"), "mine").expect("a file");
    let done = Arc::new(AtomicBool::new(false));
    let thief = {
        let (inside, outside, done) = (inside.clone(), outside.clone(), Arc::clone(&done));
        std::thread::spawn(move || {
            let mut swaps = 0_u32;
            while !done.load(Ordering::Relaxed) {
                // The folder on the way, and the file itself, are links to outside for a moment.
                let _ = std::fs::rename(inside.join("mine"), inside.join("aside"));
                let _ = symlink(&outside, inside.join("mine"));
                let _ = std::fs::remove_file(inside.join("mine"));
                let _ = std::fs::rename(inside.join("aside"), inside.join("mine"));
                let _ = symlink(outside.join("secret.txt"), inside.join("next"));
                let _ = std::fs::rename(inside.join("next"), inside.join("file"));
                let _ = std::fs::write(inside.join("next"), "mine");
                let _ = std::fs::rename(inside.join("next"), inside.join("file"));
                swaps += 1;
            }
            swaps
        })
    };
    let folder = Folder::of(&inside).expect("the folder");
    let until = std::time::Instant::now() + Duration::from_millis(700);
    let (mut read, mut refused) = (0_u32, 0_u32);
    while std::time::Instant::now() < until {
        for path in ["mine/secret.txt", "file"] {
            match folder.at(Path::new(path)) {
                Ok(thing @ Thing::File(..)) => {
                    let text = text_of_any(thing);
                    assert!(text == "mine" || text.is_empty(), "{path} gave {text:?}");
                    read += 1;
                }
                _ => refused += 1,
            }
        }
        // What is removed is never the file outside.
        let _ = folder.remove(Path::new("mine/other.txt"));
        let _ = folder.place("none.part", Path::new("mine/secret.txt"));
    }
    done.store(true, Ordering::Relaxed);
    let swaps = thief.join().expect("the thief");
    assert!(read > 0 && refused > 0 && swaps > 0, "{read} read, {refused} refused, {swaps} swaps");
    assert_eq!(std::fs::read(outside.join("secret.txt")).expect("kept"), b"secret");
}

/// The text of a file which may be written to while it is read.
#[cfg(unix)]
fn text_of_any(thing: Thing) -> String {
    let Thing::File(mut file, _) = thing else { panic!("no file : {thing:?}") };
    let mut text = String::new();
    file.read_to_string(&mut text).expect("read");
    text
}
