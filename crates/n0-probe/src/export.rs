//! A report becomes visible only after validation, a complete write and file sync.
use crate::report::RecordV2;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub struct ReportFile {
    destination: PathBuf,
    #[cfg(unix)]
    parent: PathBuf,
    temporary: NamedTempFile,
}

impl ReportFile {
    /// Reserve a same-directory temporary file before running inference.
    /// Existing destinations, including symlinks, are never replaced.
    pub fn prepare(destination: &Path) -> Result<Self, String> {
        if destination.file_name().is_none() {
            return Err("report destination must name a file".into());
        }
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|_| "cannot create report directory")?;
        let parent = fs::canonicalize(parent).map_err(|_| "cannot resolve report directory")?;
        let destination = parent.join(destination.file_name().unwrap());
        match fs::symlink_metadata(&destination) {
            Ok(_) => return Err("report destination already exists".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("cannot inspect report destination".into()),
        }
        let temporary = tempfile::Builder::new()
            .prefix(".mj-n0-report-")
            .tempfile_in(&parent)
            .map_err(|_| "cannot create report temporary file")?;
        Ok(Self {
            destination: destination.to_path_buf(),
            #[cfg(unix)]
            parent: parent.to_path_buf(),
            temporary,
        })
    }

    pub fn save(mut self, record: &RecordV2) -> Result<(), String> {
        let json = record.to_json()?;
        self.temporary
            .write_all(json.as_bytes())
            .map_err(|_| "cannot write report")?;
        self.temporary
            .write_all(b"\n")
            .map_err(|_| "cannot write report")?;
        self.temporary
            .as_file()
            .sync_all()
            .map_err(|_| "cannot sync report")?;
        // persist_noclobber publishes a complete file atomically on the same filesystem.
        // A competing writer that wins the destination leaves this writer's file intact.
        self.temporary
            .persist_noclobber(&self.destination)
            .map_err(|_| "report publication failed; destination may already exist")?;
        #[cfg(unix)]
        fs::File::open(&self.parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|_| "report published but directory sync failed")?;
        Ok(())
    }
}
