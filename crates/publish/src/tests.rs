use std::{
    env,
    process::{Child, Command},
    time::{Duration, Instant},
};

use super::*;

fn publish(
    directory: &Path,
    target: &Path,
    expected: Option<&FileIdentity>,
    bytes: &[u8],
) -> io::Result<Publish> {
    Publisher::new(directory).write(target, expected, |file| file.write_all(bytes))
}

fn publish_at(
    directory: &Path,
    target: &Path,
    expected: Option<&FileIdentity>,
    bytes: &[u8],
    checkpoint: impl FnMut(Checkpoint) -> io::Result<()>,
) -> io::Result<Publish> {
    Publisher::new(directory).write_at(target, expected, |file| file.write_all(bytes), checkpoint)
}

fn recover_publishes(
    directory: &Path,
    draft: impl FnMut(&Path, &Path, Option<FileIdentity>, Vec<u8>) -> io::Result<()>,
    conflict: impl FnMut(&Path, &Path),
    error: impl FnMut(&Path, io::Error),
) {
    Publisher::recover(directory, draft, conflict, error);
}

const ORIGINAL: &[u8] = b"original generation";
const DRAFT: &[u8] = b"local generation";
const FOREIGN: &[u8] = b"another writer's generation";
const ROOT: &str = "PUBLISH_TEST_ROOT";
const OPERATION: &str = "PUBLISH_TEST_OPERATION";

fn wait_for(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !path.exists() {
        assert!(Instant::now() < deadline, "timed out waiting for {path:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn child(root: &Path, operation: &str) -> Child {
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("folio-publish-test-")
    );
    assert!(root.starts_with(env::temp_dir().canonicalize().unwrap()));
    let executable = env::current_exe().unwrap();
    assert!(!executable.starts_with("/Applications"));
    Command::new(executable)
        .args(["--exact", "tests::publish_child", "--nocapture"])
        .env(ROOT, root)
        .env(OPERATION, operation)
        .spawn()
        .unwrap()
}

#[test]
fn publish_child() {
    let Some(root) = env::var_os(ROOT).map(PathBuf::from) else {
        return;
    };
    assert!(root.starts_with(env::temp_dir().canonicalize().unwrap()));
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("folio-publish-test-")
    );
    let operation = env::var(OPERATION).unwrap();
    let target = root.join("Exhibit.pdf");
    if operation == "foreign" || operation == "same-bytes" {
        let bytes = if operation == "foreign" {
            FOREIGN
        } else {
            ORIGINAL
        };
        let next = root.join("external");
        fs::write(&next, bytes).unwrap();
        fs::rename(next, &target).unwrap();
        return;
    }
    let identity = file_identity(&target).unwrap();
    let selected = match operation.as_str() {
        "before-check" => Checkpoint::Check,
        "before-swap" => Checkpoint::Replace,
        "after-swap" => Checkpoint::DirectorySync,
        _ => panic!("unknown checkpoint"),
    };
    let result = publish_at(
        &root.join("journal"),
        &target,
        identity.as_ref(),
        DRAFT,
        |point| {
            if point == selected || (operation == "after-swap" && point == Checkpoint::Replace) {
                let suffix = if point == Checkpoint::DirectorySync {
                    "published"
                } else {
                    "ready"
                };
                fs::write(root.join(suffix), []).unwrap();
                wait_for(&root.join(format!("{suffix}-continue")));
            }
            Ok(())
        },
    )
    .unwrap();
    match result {
        Publish::Changed { draft, .. } => {
            drop(draft);
            fs::write(root.join("changed"), []).unwrap();
        }
        Publish::Written {
            conflict: Some(path),
            cleanup_error: None,
            ..
        } => {
            fs::write(root.join("copy"), path.to_str().unwrap()).unwrap();
        }
        _ => panic!("expected a conflict"),
    }
}

fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let directory = tempfile::Builder::new()
        .prefix("folio-publish-test-")
        .tempdir()
        .unwrap();
    let root = directory.path().canonicalize().unwrap();
    let target = root.join("Exhibit.pdf");
    fs::write(&target, ORIGINAL).unwrap();
    (directory, root, target)
}

#[test]
fn change_seen_before_swap_refuses_even_if_replacement_has_identical_bytes() {
    for (writer, bytes) in [("foreign", FOREIGN), ("same-bytes", ORIGINAL)] {
        let (_directory, root, target) = fixture();
        let mut publisher = child(&root, "before-check");
        wait_for(&root.join("ready"));
        assert!(child(&root, writer).wait().unwrap().success());
        fs::write(root.join("ready-continue"), []).unwrap();
        assert!(publisher.wait().unwrap().success());
        assert!(root.join("changed").is_file());
        assert_eq!(fs::read(&target).unwrap(), bytes);
        let mut recovered = Vec::new();
        recover_publishes(
            &root.join("journal"),
            |_, path, _, draft| {
                assert_eq!(path, target);
                recovered.push(draft);
                Ok(())
            },
            |_, _| panic!("refused conflict"),
            |path, error| panic!("{path:?}: {error}"),
        );
        assert_eq!(recovered, [DRAFT]);
        assert!(fs::read_dir(root.join("journal")).unwrap().next().is_none());
    }
}

#[test]
fn change_after_last_check_keeps_both_files() {
    let (_directory, root, target) = fixture();
    let mut publisher = child(&root, "before-swap");
    wait_for(&root.join("ready"));
    assert!(child(&root, "foreign").wait().unwrap().success());
    fs::write(root.join("ready-continue"), []).unwrap();
    assert!(publisher.wait().unwrap().success());
    let copy = PathBuf::from(fs::read_to_string(root.join("copy")).unwrap());
    assert_eq!(copy.parent(), Some(root.as_path()));
    assert!(
        copy.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Exhibit (conflicted copy ")
    );
    assert_eq!(fs::read(copy).unwrap(), FOREIGN);
    assert_eq!(fs::read(target).unwrap(), DRAFT);
}

#[test]
fn kill_after_swap_recovers_displaced_file_without_swapping_back() {
    for newer in [false, true] {
        let (_directory, root, target) = fixture();
        let mut publisher = child(&root, "after-swap");
        wait_for(&root.join("ready"));
        assert!(child(&root, "foreign").wait().unwrap().success());
        fs::write(root.join("ready-continue"), []).unwrap();
        wait_for(&root.join("published"));
        assert_eq!(fs::read(&target).unwrap(), DRAFT);
        recover_publishes(
            &root.join("journal"),
            |_, _, _, _| panic!("live draft"),
            |_, _| panic!("live conflict"),
            |path, error| panic!("{path:?}: {error}"),
        );
        publisher.kill().unwrap();
        assert!(!publisher.wait().unwrap().success());
        if newer {
            assert!(child(&root, "same-bytes").wait().unwrap().success());
        }
        let mut copies = Vec::new();
        recover_publishes(
            &root.join("journal"),
            |_, _, _, _| panic!("published draft"),
            |path, copy| {
                assert_eq!(path, target);
                copies.push(copy.to_owned());
            },
            |path, error| panic!("{path:?}: {error}"),
        );
        assert_eq!(copies.len(), 1);
        assert_eq!(fs::read(&copies[0]).unwrap(), FOREIGN);
        assert_eq!(
            fs::read(&target).unwrap(),
            if newer { ORIGINAL } else { DRAFT }
        );
        assert!(fs::read_dir(root.join("journal")).unwrap().next().is_none());
    }
}

#[test]
fn kill_before_swap_turns_the_complete_stage_into_a_draft() {
    let (_directory, root, target) = fixture();
    let mut publisher = child(&root, "before-swap");
    wait_for(&root.join("ready"));
    assert!(child(&root, "foreign").wait().unwrap().success());
    publisher.kill().unwrap();
    assert!(!publisher.wait().unwrap().success());
    let mut drafts = Vec::new();
    recover_publishes(
        &root.join("journal"),
        |_, path, _, bytes| {
            assert_eq!(path, target);
            drafts.push(bytes);
            Ok(())
        },
        |_, _| panic!("unpublished conflict"),
        |path, error| panic!("{path:?}: {error}"),
    );
    assert_eq!(drafts, [DRAFT]);
    assert_eq!(fs::read(target).unwrap(), FOREIGN);
}

#[test]
fn failure_at_each_checkpoint_leaves_a_whole_file_and_can_be_retried() {
    for failure in [
        Checkpoint::Write,
        Checkpoint::Sync,
        Checkpoint::Replace,
        Checkpoint::DirectorySync,
    ] {
        let (_directory, root, target) = fixture();
        let journal = root.join("journal");
        let expected = file_identity(&target).unwrap().unwrap();
        let result = publish_at(&journal, &target, Some(&expected), DRAFT, |point| {
            if point == failure {
                Err(io::Error::other("injected"))
            } else {
                Ok(())
            }
        });
        let mut imported = 0;
        recover_publishes(
            &journal,
            |_, _, disk, bytes| {
                assert_eq!(disk.as_ref(), Some(&expected));
                assert_eq!(bytes, DRAFT);
                imported += 1;
                Ok(())
            },
            |_, _| panic!("unexpected conflict"),
            |path, error| panic!("{path:?}: {error}"),
        );
        if failure == Checkpoint::DirectorySync {
            assert!(matches!(
                result,
                Ok(Publish::Written {
                    cleanup_error: Some(_),
                    ..
                })
            ));
            assert_eq!(fs::read(&target).unwrap(), DRAFT);
        } else {
            assert!(result.is_err());
            assert_eq!(fs::read(&target).unwrap(), ORIGINAL);
            assert!(matches!(
                publish(&journal, &target, Some(&expected), DRAFT).unwrap(),
                Publish::Written {
                    conflict: None,
                    cleanup_error: None,
                    ..
                }
            ));
        }
        assert_eq!(imported, usize::from(failure == Checkpoint::Replace));
        assert_eq!(fs::read(&target).unwrap(), DRAFT);
        assert!(fs::read_dir(journal).unwrap().next().is_none());
    }
}

#[cfg(target_os = "macos")]
#[test]
fn save_preserves_file_access_and_attributes() {
    use std::{
        ffi::c_void,
        os::unix::{fs::PermissionsExt as _, io::AsRawFd},
    };
    let (_directory, root, target) = fixture();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    let attribute = c"com.folio.test";
    let value = b"unchanged attribute";
    let file = File::open(&target).unwrap();
    assert_eq!(
        unsafe {
            libc::fsetxattr(
                file.as_raw_fd(),
                attribute.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
                0,
            )
        },
        0
    );
    let expected = file_identity(&target).unwrap();
    assert!(matches!(
        publish(&root.join("journal"), &target, expected.as_ref(), DRAFT).unwrap(),
        Publish::Written {
            conflict: None,
            cleanup_error: None,
            ..
        }
    ));
    let file = File::open(&target).unwrap();
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o640);
    let mut bytes = [0_u8; 64];
    let length = unsafe {
        libc::fgetxattr(
            file.as_raw_fd(),
            attribute.as_ptr(),
            bytes.as_mut_ptr().cast::<c_void>(),
            bytes.len(),
            0,
            0,
        )
    };
    assert_eq!(&bytes[..usize::try_from(length).unwrap()], value);
    assert_eq!(fs::read(target).unwrap(), DRAFT);
}

#[cfg(target_os = "linux")]
#[test]
fn save_preserves_file_access() {
    use std::os::unix::fs::PermissionsExt as _;

    let (_directory, root, target) = fixture();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    let expected = file_identity(&target).unwrap();
    let journal = root.join("journal");
    assert!(matches!(
        publish(&journal, &target, expected.as_ref(), DRAFT).unwrap(),
        Publish::Written {
            conflict: None,
            cleanup_error: None,
            ..
        }
    ));
    let mode = fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
    assert_eq!(fs::read(target).unwrap(), DRAFT);
}

/// Keep the file from being replaced, as another program or Finder can.
#[cfg(target_os = "macos")]
fn hold(path: &Path) -> impl Drop {
    use std::os::unix::ffi::OsStrExt as _;

    struct Held(std::ffi::CString);
    impl Drop for Held {
        fn drop(&mut self) {
            assert_eq!(unsafe { libc::chflags(self.0.as_ptr(), 0) }, 0);
        }
    }
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    assert_eq!(
        unsafe { libc::chflags(path.as_ptr(), libc::UF_IMMUTABLE) },
        0
    );
    Held(path)
}

#[cfg(target_os = "windows")]
fn hold(path: &Path) -> impl Drop {
    use std::os::windows::fs::OpenOptionsExt as _;

    struct Held(Option<File>);
    impl Drop for Held {
        fn drop(&mut self) {
            self.0.take();
        }
    }
    const FILE_SHARE_READ: u32 = 1;
    Held(Some(
        File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .unwrap(),
    ))
}

/// The caller still has what it wanted to write. A draft that stays behind
/// would come back after a later save, older than the file.
// Linux lets only the administrator hold a file.
#[cfg(not(target_os = "linux"))]
#[test]
fn a_refused_replacement_leaves_nothing_behind() {
    let (_directory, root, target) = fixture();
    let journal = root.join("journal");
    let identity = file_identity(&target).unwrap();
    let mut held = None;
    let result = publish_at(&journal, &target, identity.as_ref(), DRAFT, |point| {
        if point == Checkpoint::Replace {
            held = Some(hold(&target));
        }
        Ok(())
    });
    assert!(result.is_err());
    drop(held);
    assert_eq!(fs::read(&target).unwrap(), ORIGINAL);
    assert_eq!(fs::read_dir(&journal).unwrap().count(), 0);
    let staged = fs::read_dir(&root).unwrap().filter(|entry| {
        let name = entry.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with(STAGE_PREFIX)
    });
    assert_eq!(staged.count(), 0);

    let identity = file_identity(&target).unwrap();
    assert!(matches!(
        publish(&journal, &target, identity.as_ref(), DRAFT).unwrap(),
        Publish::Written {
            conflict: None,
            cleanup_error: None,
            ..
        }
    ));
    assert_eq!(fs::read(&target).unwrap(), DRAFT);
}

#[test]
fn only_the_file_that_was_seen_is_replaced() {
    let (_directory, root, target) = fixture();
    let ready = root.join("ready");
    let seen = file_identity(&target).unwrap();
    fs::write(&ready, DRAFT).unwrap();
    let now = replace_observed(&target, &ready, seen).unwrap();
    assert_eq!(now, file_identity(&target).unwrap());
    assert_eq!(fs::read(&target).unwrap(), DRAFT);
    assert!(!ready.exists());
    fs::write(&ready, ORIGINAL).unwrap();
    for wrong in [seen, None] {
        assert_eq!(replace_observed(&target, &ready, wrong).unwrap(), None);
        assert_eq!(fs::read(&target).unwrap(), DRAFT);
    }
    fs::remove_file(&target).unwrap();
    assert!(replace_observed(&target, &ready, None).unwrap().is_some());
    assert_eq!(fs::read(&target).unwrap(), ORIGINAL);
}

/// Everybody reads the file, adds a line and puts it back, as Folio in a room and the programs
/// beside it do.
#[test]
fn writers_at_the_same_time_lose_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Deal.folio");
    fs::write(&path, "").unwrap();
    let add = |who: usize| {
        let path = path.clone();
        let ready = folder.path().join(format!("ready-{who}"));
        move || {
            for round in 0..LINES {
                loop {
                    // Windows has none for a moment while another is put there.
                    let Ok((mut bytes, stamp)) = read_version(&path) else {
                        continue;
                    };
                    bytes.extend_from_slice(format!("{who} said {round}\n").as_bytes());
                    let is_there = if who == 0 {
                        fs::write(&ready, &bytes).unwrap();
                        replace_observed(&path, &ready, Some(stamp)).is_ok_and(|put| put.is_some())
                    } else {
                        let written = Publisher::default()
                            .write(&path, Some(&stamp), |file| file.write_all(&bytes));
                        written.is_ok_and(|written| written.checked().is_ok())
                    };
                    if is_there {
                        break;
                    }
                }
            }
        }
    };
    const LINES: usize = 20;
    std::thread::scope(|threads| {
        for who in 0..3 {
            threads.spawn(add(who));
        }
    });
    let text = fs::read_to_string(&path).unwrap();
    let mut lost = Vec::new();
    for who in 0..3 {
        for round in 0..LINES {
            let line = format!("{who} said {round}");
            if text.lines().filter(|one| *one == line).count() != 1 {
                lost.push(line);
            }
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}
