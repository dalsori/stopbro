//! Gestores de paquetes: cada proyecto usa el suyo.

use std::path::Path;

/// Gestor de paquetes de un proyecto JavaScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Js {
    Npm,
    Pnpm,
    /// yarn 1 (classic).
    Yarn,
    /// yarn 2+ (berry): otra orden de auditoría y, con PnP, sin `node_modules`.
    YarnBerry,
    Bun,
}

/// Gestor que usa el proyecto: manda el campo `packageManager` y, si no está,
/// el fichero de bloqueo.
pub fn js(root: &Path) -> Js {
    if let Some(js) = from_field(root) {
        return js;
    }
    if root.join("pnpm-lock.yaml").exists() {
        return Js::Pnpm;
    }
    if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
        return Js::Bun;
    }
    if root.join("yarn.lock").exists() {
        return yarn(root);
    }
    Js::Npm
}

fn from_field(root: &Path) -> Option<Js> {
    let text = std::fs::read_to_string(root.join("package.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let pm = v.get("packageManager")?.as_str()?;
    let (name, version) = pm.split_once('@').unwrap_or((pm, ""));
    Some(match name {
        "pnpm" => Js::Pnpm,
        "bun" => Js::Bun,
        "yarn" if version.starts_with('1') => Js::Yarn,
        "yarn" => Js::YarnBerry,
        _ => Js::Npm,
    })
}

fn yarn(root: &Path) -> Js {
    if root.join(".yarnrc.yml").exists() {
        Js::YarnBerry
    } else {
        Js::Yarn
    }
}

impl Js {
    pub fn bin(self) -> &'static str {
        match self {
            Js::Npm => "npm",
            Js::Pnpm => "pnpm",
            Js::Yarn | Js::YarnBerry => "yarn",
            Js::Bun => "bun",
        }
    }

    /// Cómo instala este gestor una dependencia de desarrollo. Sustituye a
    /// `{add}` en los textos de instalación.
    pub fn add_dev(self) -> &'static str {
        match self {
            Js::Npm => "npm i -D",
            Js::Pnpm => "pnpm add -D",
            Js::Yarn | Js::YarnBerry => "yarn add -D",
            Js::Bun => "bun add -d",
        }
    }

    /// Ejecuta un binario del proyecto cuando no aparece en
    /// `node_modules/.bin`. Nunca descarga nada: un commit no es el momento.
    pub fn exec(self, root: &Path, bin: &str) -> Option<Vec<String>> {
        let pm = which::which(self.bin())
            .ok()?
            .to_string_lossy()
            .into_owned();
        let modules = root.join("node_modules").exists();
        let argv = match self {
            Js::Npm => {
                let npx = which::which("npx").ok()?.to_string_lossy().into_owned();
                vec![npx, "--no-install".into(), bin.into()]
            }
            Js::Pnpm => vec![pm, "exec".into(), bin.into()],
            Js::Yarn => vec![pm, "run".into(), bin.into()],
            // Con Plug'n'Play no hay node_modules que mirar.
            Js::YarnBerry => return Some(vec![pm, "exec".into(), bin.into()]),
            Js::Bun => vec![pm, "run".into(), bin.into()],
        };
        modules.then_some(argv)
    }
}

/// Auditoría de dependencias con el gestor del proyecto.
pub fn js_audit(root: &Path) -> Result<Vec<String>, String> {
    let g = js(root);
    let bin = which::which(g.bin())
        .map_err(|_| format!("{} no está instalado", g.bin()))?
        .to_string_lossy()
        .into_owned();
    let args: &[&str] = match g {
        Js::Npm => &["audit", "--audit-level=high", "--omit=dev"],
        Js::Pnpm => &["audit", "--audit-level=high", "--prod"],
        Js::Yarn => &["audit", "--level", "high", "--groups", "dependencies"],
        Js::YarnBerry => &[
            "npm",
            "audit",
            "--severity",
            "high",
            "--environment",
            "production",
        ],
        Js::Bun => &["audit", "--prod"],
    };
    let mut argv = vec![bin];
    argv.extend(args.iter().map(|s| s.to_string()));
    Ok(argv)
}

/// Cómo se instala una herramienta de Python en este proyecto. Sustituye a
/// `{pip}` en los textos de instalación.
pub fn py_install(root: &Path) -> &'static str {
    if root.join("uv.lock").exists() || root.join("uv.toml").exists() {
        "uv tool install"
    } else if root.join("poetry.lock").exists() {
        "poetry add --group dev"
    } else {
        "pip install"
    }
}

/// Pone las órdenes del proyecto en un texto de instalación.
pub fn render(root: &Path, s: &str) -> String {
    let mut out = s.to_string();
    if out.contains("{add}") {
        out = out.replace("{add}", js(root).add_dev());
    }
    if out.contains("{pip}") {
        out = out.replace("{pip}", py_install(root));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(name);
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn el_lockfile_decide_el_gestor() {
        let d = tmp("stopbro-test-pkgm-lock");
        std::fs::write(d.join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(js(&d), Js::Pnpm);
        assert_eq!(js(&d).add_dev(), "pnpm add -D");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn package_manager_manda_sobre_el_lockfile() {
        let d = tmp("stopbro-test-pkgm-field");
        std::fs::write(d.join("package-lock.json"), "{}").unwrap();
        std::fs::write(d.join("package.json"), r#"{"packageManager":"yarn@4.1.0"}"#).unwrap();
        assert_eq!(js(&d), Js::YarnBerry);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn render_pone_el_gestor_del_proyecto() {
        let d = tmp("stopbro-test-pkgm-render");
        std::fs::write(d.join("bun.lock"), "").unwrap();
        std::fs::write(d.join("uv.lock"), "").unwrap();
        assert_eq!(render(&d, "{add} eslint"), "bun add -d eslint");
        assert_eq!(render(&d, "{pip} ruff"), "uv tool install ruff");
        assert_eq!(render(&d, "apt install python3"), "apt install python3");
        std::fs::remove_dir_all(&d).ok();
    }
}
