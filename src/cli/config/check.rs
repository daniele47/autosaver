use anyhow::bail;

use crate::cli::config::{CliContext, Paths};

impl CliContext {
    pub fn checks(&self) -> anyhow::Result<()> {
        let run_dir = &self.paths[&Paths::Run];
        let backup_dir = &self.paths[&Paths::Backup];
        let root_dir = &self.paths[&Paths::Root];

        for dir in [run_dir, backup_dir] {
            dir.find(|f| {
                if f.entry.file_type().is_ok_and(|f| f.is_symlink()) {
                    if let Ok(canon_path) = f.path.canonicalize()
                        && !canon_path.path().starts_with(root_dir.path())
                    {
                        let msg = "Symlink inside a resource directory points \
                            outside the root directory:";
                        let from = f.path.to_rel(root_dir)?;
                        let from = from.display();
                        let to = canon_path.display();
                        bail!("{msg} '{from}' -> '{to}'");
                    }
                }
                Ok(true)
            })?;
        }

        Ok(())
    }
}
