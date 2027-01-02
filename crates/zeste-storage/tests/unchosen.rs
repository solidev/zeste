//! A storage nobody chose (`ZESTE_STORAGE` not set): its first write says
//! where the files go, once; nothing else does. A process of its own: it
//! moves to a folder of its own.

use std::sync::{Arc, Mutex};

use zeste_storage::{Place, Storage};

/// What is logged.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_first_write_says_where() {
    let dir = std::env::temp_dir().join(format!("zeste-unchosen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    std::env::set_current_dir(&dir).unwrap();
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let said = || String::from_utf8(log.0.lock().unwrap().clone()).unwrap();

    let storage = Storage::from_env().unwrap();
    assert_eq!(storage.get("a.txt").await.unwrap(), None);
    assert_eq!(storage.init().await, Ok(Place::Folder(dir.join("media"))));
    assert_eq!(said(), "");
    storage.put("a.txt", b"a").await.unwrap();
    storage.put("b.txt", b"b").await.unwrap();
    let warning = format!(
        "ZESTE_STORAGE is not set: files are written in {}",
        dir.join("media").display()
    );
    assert_eq!(said().matches(&warning).count(), 1, "{}", said());

    let chosen = Storage::local(dir.join("chosen")).unwrap();
    chosen.put("a.txt", b"a").await.unwrap();
    assert_eq!(said().lines().count(), 1, "{}", said());
    std::fs::remove_dir_all(&dir).unwrap();
}
