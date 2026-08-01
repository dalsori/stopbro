//! Lo justo de git.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .context("no se pudo ejecutar git")?;
    if !out.status.success() {
        bail!(
            "git {} falló: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Raíz del repositorio que contiene `cwd`.
pub fn root() -> Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(&cwd)
        .output()
        .context("no se pudo ejecutar git (¿está instalado?)")?;
    if !out.status.success() {
        bail!("esto no es un repositorio git");
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(PathBuf::from(p))
}

/// Ficheros en el índice, sin los borrados: no tiene sentido pasarle a un
pub fn staged_files(root: &Path) -> Result<Vec<PathBuf>> {
    let out = git(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ],
    )?;
    Ok(out
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect())
}

/// Diff del índice. Es lo único que se le envía a la IA.
pub fn staged_diff(root: &Path) -> Result<String> {
    git(root, &["diff", "--cached", "--no-color", "-U3"])
}

/// Rango de commits que se van a empujar. Con upstream configurado es lo que
fn push_range(root: &Path) -> String {
    if let Ok(up) = git(root, &["rev-parse", "--abbrev-ref", "@{upstream}"]) {
        return format!("{}..HEAD", up.trim());
    }
    for base in ["origin/main", "origin/master", "main", "master"] {
        let head = branch(root);
        if head == base {
            continue;
        }
        if git(root, &["rev-parse", "--verify", base]).is_ok() {
            return format!("{base}...HEAD");
        }
    }
    format!("{EMPTY_TREE}..HEAD")
}

/// SHA del árbol vacío. Constante en todo git.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// Diff de lo que se va a empujar.
pub fn push_diff(root: &Path) -> Result<String> {
    git(root, &["diff", "--no-color", &push_range(root)])
}

/// Ficheros tocados por lo que se va a empujar.
pub fn push_files(root: &Path) -> Result<Vec<PathBuf>> {
    let out = git(
        root,
        &[
            "diff",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
            &push_range(root),
        ],
    )?;
    Ok(out
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect())
}

/// Ficheros con cambios en el árbol de trabajo que no están en el índice.
pub fn dirty_files(root: &Path) -> Result<Vec<PathBuf>> {
    let out = git(root, &["diff", "--name-only", "-z"])?;
    Ok(out
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect())
}

pub fn add(root: &Path, files: &[PathBuf]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let mut args: Vec<String> = vec!["add".into(), "--".into()];
    args.extend(files.iter().map(|p| p.to_string_lossy().into_owned()));
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    git(root, &refs)?;
    Ok(())
}

pub fn branch(root: &Path) -> String {
    git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Directorio de hooks, respetando `core.hooksPath` (husky y compañía lo
pub fn hooks_dir(root: &Path) -> Result<PathBuf> {
    if let Ok(p) = git(root, &["config", "--get", "core.hooksPath"]) {
        let p = p.trim();
        if !p.is_empty() {
            let p = PathBuf::from(p);
            return Ok(if p.is_absolute() { p } else { root.join(p) });
        }
    }
    let common = git(root, &["rev-parse", "--git-common-dir"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| ".git".into());
    let common = PathBuf::from(&common);
    let common = if common.is_absolute() {
        common
    } else {
        root.join(common)
    };
    Ok(common.join("hooks"))
}

/// ¿Hay algo que commitear? Un `git commit` sin cambios en el índice es un
pub fn has_staged(root: &Path) -> bool {
    Command::new("git")
        .args(["diff", "--cached", "--quiet"])
        .current_dir(root)
        .status()
        .map(|s| !s.success())
        .unwrap_or(false)
}

/// Un merge en curso: el mensaje lo genera git y las comprobaciones de estilo
pub fn is_merge(root: &Path) -> bool {
    let common = git(root, &["rev-parse", "--git-dir"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| ".git".into());
    let d = PathBuf::from(&common);
    let d = if d.is_absolute() { d } else { root.join(d) };
    d.join("MERGE_HEAD").exists()
}
