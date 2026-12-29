//! Drawing: the drawings the cache lacks made by `d2`, several at a time,
//! and the cache pruned of those no page uses.

use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::pages::Job;
use crate::settings::Settings;

/// Draws what the cache does not have, several at a time; the errors.
pub(crate) fn render(settings: &Settings, jobs: BTreeMap<String, Job>) -> Vec<String> {
    let missing: Vec<(String, Job)> = jobs
        .into_iter()
        .filter(|(file, _)| !settings.cache.join(file).is_file())
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .min(missing.len());
    let queue = Mutex::new(missing.into_iter());
    let errors = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().map(|mut q| q.next()).unwrap_or(None);
                    let Some((file, job)) = next else { break };
                    if let Err(error) = draw(settings, &file, &job)
                        && let Ok(mut errors) = errors.lock()
                    {
                        errors.push(error);
                    }
                }
            });
        }
    });
    let mut errors = errors.into_inner().unwrap_or_default();
    // A diagram refused is refused in every theme: said once.
    errors.sort();
    errors.dedup();
    errors
}

/// One drawing, into the cache.
fn draw(settings: &Settings, file: &str, job: &Job) -> Result<(), String> {
    let mut child = Command::new(&settings.d2)
        .args(["--theme", &job.theme.to_string()])
        .args(["--layout", &job.layout])
        .args(["--pad", &settings.pad.to_string()])
        // A width and a height: a small diagram is shown at its size.
        .args(["--scale", "1", "--omit-version", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: cannot run {}: {e}", job.place, settings.d2.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(job.source.as_bytes())
            .map_err(|e| format!("{}: cannot give D2 the diagram: {e}", job.place))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("{}: D2 did not finish: {e}", job.place))?;
    if !output.status.success() || output.stdout.is_empty() {
        let said = String::from_utf8_lossy(&output.stderr);
        let said = said.trim().replace('\n', "\n  ");
        return Err(format!(
            "{}: D2 refuses the diagram (its lines are counted from the block's first):\n  {said}",
            job.place
        ));
    }
    // Written aside then renamed: a build that stops leaves no half file.
    let path = settings.cache.join(file);
    let partial = settings.cache.join(format!("{file}.partial"));
    std::fs::write(&partial, &output.stdout)
        .and_then(|()| std::fs::rename(&partial, &path))
        .map_err(|e| format!("{}: cannot write {}: {e}", job.place, path.display()))
}

/// Removes from the cache the drawings no page uses any more.
pub(crate) fn prune(cache: &Path, used: &HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.ends_with(".svg") && !used.contains(name) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
