//! Watched-folder IFTTT trigger loop powered by `notify`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{EventKind, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::pipeline::{
    ExecutionMode, FileReport, ProcessOptions, run_recipe_on_file_fanout,
};
use crate::recipe::Recipe;

/// Default debounce interval preventing duplicate triggers while editors finish writing.
const DEFAULT_DEBOUNCE_MS: u64 = 250;

/// Event emitted by [`watch_folder`] as incoming files are processed.
#[derive(Debug, Clone)]
pub enum WatchEvent {
    /// A file matched a recipe rule and was exported.
    Processed(FileReport),
    /// A file matched a recipe rule but failed processing.
    Failed {
        /// Path of the file that failed.
        path: PathBuf,
        /// Error description.
        error: String,
    },
}

/// Watches `watch_dir` recursively and runs `recipe` whenever files are created or modified.
///
/// The loop exits cleanly when `stop_flag` becomes `true`.
///
/// # Errors
///
/// Returns [`Error::InvalidRecipe`] if the recipe is invalid, [`Error::Io`] if `watch_dir` cannot
/// be read, or [`Error::Watch`] if the OS watcher fails to start.
pub fn watch_folder<F>(
    recipe: &Recipe,
    watch_dir: &Path,
    output_dir: &Path,
    stop_flag: &Arc<AtomicBool>,
    mut on_event: F,
) -> Result<()>
where
    F: FnMut(WatchEvent),
{
    recipe.validate()?;
    if !watch_dir.exists() {
        return Err(Error::io(
            watch_dir,
            std::io::Error::new(std::io::ErrorKind::NotFound, "watch directory not found"),
        ));
    }
    fs::create_dir_all(output_dir).map_err(|err| Error::io(output_dir, err))?;
    let canonical_out = fs::canonicalize(output_dir).ok();

    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })
    .map_err(|err| Error::Watch {
        detail: err.to_string(),
    })?;

    watcher
        .watch(watch_dir, RecursiveMode::Recursive)
        .map_err(|err| Error::Watch {
            detail: err.to_string(),
        })?;

    let debounce = Duration::from_millis(DEFAULT_DEBOUNCE_MS);
    let mut last_handled: HashMap<PathBuf, Instant> = HashMap::new();

    while !stop_flag.load(Ordering::Relaxed) {
        let event = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(ev)) => ev,
            Ok(Err(err)) => {
                tracing::warn!("watch event error: {err}");
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
            continue;
        }

        for path in event.paths {
            if !path.is_file() {
                continue;
            }
            if let (Some(out_dir), Ok(cand)) = (&canonical_out, fs::canonicalize(&path))
                && cand.starts_with(out_dir)
            {
                continue;
            }
            let now = Instant::now();
            if let Some(prev) = last_handled.get(&path)
                && now.duration_since(*prev) < debounce
            {
                continue;
            }
            last_handled.insert(path.clone(), now);

            match run_recipe_on_file_fanout(
                recipe,
                &path,
                output_dir,
                ExecutionMode::Apply,
                ProcessOptions::default(),
            ) {
                Ok(reports) => {
                    for report in reports {
                        on_event(WatchEvent::Processed(report));
                    }
                }
                Err(err) => on_event(WatchEvent::Failed {
                    path,
                    error: err.to_string(),
                }),
            }
        }
    }

    Ok(())
}

/// A single watched-folder binding inside [`MultiWatchConfig`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiWatchEntry {
    /// Human-readable label for this watcher rule.
    pub name: String,
    /// Path to the YAML/JSON recipe executed on matched files.
    pub recipe: PathBuf,
    /// Input directory to watch recursively.
    pub input: PathBuf,
    /// Destination directory for exported assets.
    pub output: PathBuf,
}

/// Declarative multi-folder watcher daemon configuration (`export2 watch-all`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiWatchConfig {
    /// One or more watched-folder bindings run concurrently.
    pub watchers: Vec<MultiWatchEntry>,
}

impl MultiWatchConfig {
    /// Loads a multi-watcher YAML configuration file from disk.
    pub fn from_file(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path).map_err(|err| Error::io(path, err))?;
        serde_yaml::from_str(&content).map_err(|err| Error::InvalidRecipe {
            detail: err.to_string(),
        })
    }
}

/// Runs multiple folder watchers concurrently until `stop_flag` becomes `true`.
pub fn watch_multiple<F>(
    config: &MultiWatchConfig,
    stop_flag: &Arc<AtomicBool>,
    on_event: F,
) -> Result<()>
where
    F: Fn(&str, WatchEvent) + Send + Sync + 'static,
{
    if config.watchers.is_empty() {
        return Err(Error::InvalidRecipe {
            detail: "multi-watch config must define at least one watcher".to_owned(),
        });
    }
    let callback = Arc::new(on_event);
    let mut handles = Vec::with_capacity(config.watchers.len());

    for entry in &config.watchers {
        let recipe = Recipe::from_file(&entry.recipe)?;
        let input = entry.input.clone();
        let output = entry.output.clone();
        let name = entry.name.clone();
        let stop = Arc::clone(stop_flag);
        let cb = Arc::clone(&callback);
        handles.push(std::thread::spawn(move || {
            let _ = watch_folder(&recipe, &input, &output, &stop, |ev| cb(&name, ev));
        }));
    }

    for h in handles {
        let _ = h.join();
    }
    Ok(())
}
