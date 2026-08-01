//! Ejecución de herramientas externas.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Out {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    pub fn ok(&self) -> bool {
        self.code == 0
    }
    /// Salida combinada: los linters reparten sus mensajes entre ambos flujos
    pub fn all(&self) -> String {
        if self.stderr.trim().is_empty() {
            self.stdout.clone()
        } else if self.stdout.trim().is_empty() {
            self.stderr.clone()
        } else {
            format!("{}\n{}", self.stdout, self.stderr)
        }
    }
}

/// Cómo se localiza el ejecutable de un comando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// Directamente en el PATH.
    Bin,
    /// `node_modules/.bin/x`, luego el PATH, luego `npx --no-install x`.
    Js,
    /// `.venv/bin/x`, luego el PATH, luego `python -m x`.
    Py,
    /// `vendor/bin/x`, luego el PATH.
    Php,
}

pub fn have(bin: &str) -> bool {
    which::which(bin).is_ok()
}

/// Versión de una herramienta, para `stopbro doctor`. Se queda con la primera
pub fn version(bin: &str, arg: &str) -> Option<String> {
    let out = Command::new(bin).arg(arg).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let text = if text.trim().is_empty() {
        String::from_utf8_lossy(&out.stderr).to_string()
    } else {
        text
    };
    text.lines().next().map(|l| l.trim().to_string())
}

/// Traduce (via, nombre) al comando real. `None` = la herramienta no está
pub fn resolve(root: &Path, via: Via, name: &str) -> Option<Vec<String>> {
    match via {
        Via::Bin => which::which(name)
            .ok()
            .map(|p| vec![p.to_string_lossy().into_owned()]),
        Via::Js => {
            let local = root.join("node_modules").join(".bin").join(name);
            if local.exists() {
                return Some(vec![local.to_string_lossy().into_owned()]);
            }
            if let Ok(p) = which::which(name) {
                return Some(vec![p.to_string_lossy().into_owned()]);
            }
            if which::which("npx").is_ok() && root.join("node_modules").exists() {
                return Some(vec!["npx".into(), "--no-install".into(), name.into()]);
            }
            None
        }
        Via::Py => {
            if name == "python" || name == "python3" {
                return python_bin(root).map(|p| vec![p]);
            }
            for venv in [".venv", "venv", "env"] {
                let p = root.join(venv).join("bin").join(name);
                if p.exists() {
                    return Some(vec![p.to_string_lossy().into_owned()]);
                }
            }
            if let Ok(p) = which::which(name) {
                return Some(vec![p.to_string_lossy().into_owned()]);
            }
            let py = python_bin(root)?;
            Some(vec![py, "-m".into(), name.into()])
        }
        Via::Php => {
            let local = root.join("vendor").join("bin").join(name);
            if local.exists() {
                return Some(vec![local.to_string_lossy().into_owned()]);
            }
            which::which(name)
                .ok()
                .map(|p| vec![p.to_string_lossy().into_owned()])
        }
    }
}

pub fn python_bin(root: &Path) -> Option<String> {
    for venv in [".venv", "venv", "env"] {
        let p = root.join(venv).join("bin").join("python");
        if p.exists() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    for c in ["python3", "python"] {
        if let Ok(p) = which::which(c) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

/// Ejecuta un comando ya resuelto. Nunca hereda stdin: un hook que se queda
pub fn run(root: &Path, argv: &[String]) -> Result<Out> {
    let (prog, args) = argv.split_first().context("comando vacío")?;
    let out = Command::new(prog)
        .args(args)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env(
            "PYTHONPYCACHEPREFIX",
            std::env::temp_dir().join("stopbro-pycache"),
        )
        .output()
        .with_context(|| format!("ejecutando {prog}"))?;
    Ok(Out {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Igual que `run`, pero conectado a la terminal. Para `git commit`, que abre
pub fn run_inherit(root: &Path, argv: &[String], envs: &[(&str, &str)]) -> Result<i32> {
    let (prog, args) = argv.split_first().context("comando vacío")?;
    let mut cmd = Command::new(prog);
    cmd.args(args).current_dir(root);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let status = cmd.status().with_context(|| format!("ejecutando {prog}"))?;
    Ok(status.code().unwrap_or(-1))
}

/// Trocea una línea de comando respetando comillas simples y dobles. No es un
pub fn split_cmdline(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut any = false;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                any = true;
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() || any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() || any {
        out.push(cur);
    }
    out
}

/// Comando definido por el usuario en `.stopbro.toml`. El primer elemento se
pub fn resolve_user_cmd(root: &Path, via: Via, line: &str) -> Option<Vec<String>> {
    let parts = split_cmdline(line);
    let (first, rest) = parts.split_first()?;
    let mut argv = resolve(root, via, first)?;
    argv.extend(rest.iter().cloned());
    Some(argv)
}

/// Rutas de fichero tal y como se le pasan a una herramienta: relativas a la
pub fn rel_strings(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}
