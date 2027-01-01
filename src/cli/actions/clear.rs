use std::collections::HashSet;

use indexmap::{IndexMap, map::Entry};

use crate::{
    cli::{
        Cli, CliCmd,
        config::{CliContext, Paths},
    },
    fs::{abs::AbsPathStr, rel::RelPathStr},
    prof::{ProfileKind, TraverseDupPolicy, module::ModulePolicy},
    warning,
};

fn resolve<'a>(
    relpaths: impl Iterator<Item = (&'a RelPathStr, bool)>,
    dir: &AbsPathStr,
    entries: &mut IndexMap<AbsPathStr, bool>,
    canon_paths: &mut HashSet<AbsPathStr>,
) -> anyhow::Result<()> {
    for (path, ignored) in relpaths {
        for p in path.to_abs(dir)?.all_files_ord()? {
            let canon = if p.is_file() {
                p.canonicalize()?
            } else {
                continue;
            };
            canon_paths.insert(p);
            match entries.entry(canon) {
                Entry::Occupied(mut e) => {
                    e.insert(*e.get() || ignored);
                }
                Entry::Vacant(e) => {
                    e.insert(ignored);
                }
            };
        }
    }
    Ok(())
}

impl Cli {
    pub fn action_clear(&self, ctx: &CliContext) -> anyhow::Result<()> {
        match &self.cmd {
            CliCmd::Clear { act_delsymlinks } => {
                let run_dir = &ctx.paths[&Paths::Run];
                let backup_dir = &ctx.paths[&Paths::Backup];
                let root_dir = &ctx.paths[&Paths::Root];
                let mut entries = IndexMap::new();
                let mut paths = HashSet::new();
                let mut found_files = HashSet::new();

                // traverse all leaf profiles
                ctx.profiles.traverse(
                    &ctx.root_profile,
                    TraverseDupPolicy::Exclude,
                    |e| !ctx.exclude_all.contains(&e.child),
                    |ctx| {
                        match &ctx.item.kind {
                            ProfileKind::Module(module) => {
                                let this_backup_dir = backup_dir.join(ctx.item.id_or(ctx.name))?;
                                let relpaths = module
                                    .entries
                                    .iter()
                                    .map(|e| (&e.path, e.policy == ModulePolicy::Exclude));
                                resolve(relpaths, &this_backup_dir, &mut entries, &mut paths)?;
                            }
                            ProfileKind::Runner(runner) => {
                                let this_runner_dir = run_dir.join(ctx.item.id_or(ctx.name))?;
                                let relpaths = runner.entries.iter().map(|e| (&e.path, false));
                                resolve(relpaths, &this_runner_dir, &mut entries, &mut paths)?;
                            }
                            _ => {}
                        }
                        Ok(())
                    },
                )?;

                // compare found files with those tracked
                for dir in [run_dir, backup_dir] {
                    for file in dir.to_owned().all_files_ord()? {
                        let file = if file.is_file() {
                            file.canonicalize()?
                        } else {
                            continue;
                        };
                        if found_files.contains(&file) {
                            continue;
                        }
                        if let Some(ignored) = entries.get(&file) {
                            if *ignored {
                                let relpath = file.to_rel(root_dir)?;
                                Self::output_path(&relpath, ctx.col.output_path);
                                if !act_delsymlinks.allow_symlink && file.is_symlink() {
                                    warning!(
                                        "{} flag is required to delete symlinks",
                                        Self::SYMLINK_FLAG
                                    )
                                } else {
                                    ctx.prompt.question(
                                        "Do you really want to delete ignored file?",
                                        &[&file],
                                        || file.purge_path(),
                                        &ctx.col,
                                    )?;
                                }
                            }
                        } else {
                            let relpath = file.to_rel(root_dir)?;
                            Self::output_path(&relpath, ctx.col.output_path);
                            if !act_delsymlinks.allow_symlink && file.is_symlink() {
                                warning!(
                                    "{} flag is required to delete symlinks",
                                    Self::SYMLINK_FLAG
                                )
                            } else {
                                ctx.prompt.question(
                                    "Do you really want to delete untracked file?",
                                    &[&file],
                                    || file.purge_path(),
                                    &ctx.col,
                                )?;
                            }
                        }
                        found_files.insert(file);
                    }
                }

                // find invalid symlink files
                let mut files = vec![];
                for dir in [run_dir, backup_dir].iter().filter(|d| d.is_dir()) {
                    dir.find(|ctx| {
                        if ctx.entry.file_type().is_ok_and(|f| f.is_symlink()) {
                            if let Ok(metadata) = ctx.path.path().metadata() {
                                if metadata.is_file() {
                                    if paths.contains(&ctx.path) {
                                        return Ok(true);
                                    }
                                } else if metadata.is_dir() {
                                    if paths.iter().any(|p| p.path().starts_with(ctx.path.path())) {
                                        return Ok(true);
                                    }
                                }
                            }
                            files.push(ctx.path);
                        }
                        Ok(true)
                    })?;
                }
                files.sort_by_key(|p| std::cmp::Reverse(p.path().components().count()));
                for file in files {
                    let relpath = file.to_rel(root_dir)?;
                    Self::output_path(&relpath, ctx.col.output_path);
                    if !act_delsymlinks.allow_symlink {
                        warning!("{} flag is required to delete symlinks", Self::SYMLINK_FLAG)
                    } else {
                        ctx.prompt.question(
                            "Do you really want to delete invalid symlink file?",
                            &[&file],
                            || file.purge_path(),
                            &ctx.col,
                        )?;
                    }
                }

                Ok(())
            }
            _ => unreachable!("Mismatching command"),
        }
    }
}
