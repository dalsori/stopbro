//! Instalación de los hooks de git.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub const MARKER: &str = "# stopbro-hook v1";

pub const NAMES: [&str; 3] = ["pre-commit", "commit-msg", "pre-push"];

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    /// Instalado por stopbro.
    Ours,
    /// De otra herramienta.
    Foreign,
}

fn script(name: &str, bin: &str) -> String {
    let forward = match name {
        "commit-msg" => "\"$1\"",
        "pre-push" => "\"$@\"",
        _ => "",
    };
    let var = format!("STOPBRO_SKIP_{}", name.to_uppercase().replace('-', "_"));
    format!(
        r#"#!/bin/sh
{MARKER}
# Generado por `stopbro init`. Se regenera: no lo edites a mano.
# Para saltártelo una vez:  STOPBRO_SKIP=1 git commit …

[ -n "$STOPBRO_SKIP" ] && exit 0
[ -n "${var}" ] && exit 0

# Un hook anterior de otra herramienta se conservó aquí al instalar stopbro.
if [ -x "$(dirname "$0")/{name}.local" ]; then
    "$(dirname "$0")/{name}.local" "$@" || exit $?
fi

STOPBRO="{bin}"
[ -x "$STOPBRO" ] || STOPBRO="$(command -v stopbro 2>/dev/null)"
if [ -z "$STOPBRO" ]; then
    echo "stopbro no está instalado; se omiten las comprobaciones" >&2
    exit 0
fi

exec "$STOPBRO" hook {name} {forward}
"#
    )
}

pub fn state(dir: &Path, name: &str) -> State {
    let p = dir.join(name);
    match std::fs::read_to_string(&p) {
        Err(_) => State::Missing,
        Ok(t) if t.contains(MARKER) => State::Ours,
        Ok(_) => State::Foreign,
    }
}

/// Instala un hook. Devuelve `true` si conservó uno ajeno como `.local`.
pub fn install(dir: &Path, name: &str, bin: &Path) -> Result<bool> {
    std::fs::create_dir_all(dir).with_context(|| format!("creando {}", dir.display()))?;
    let path = dir.join(name);
    let mut preserved = false;

    if state(dir, name) == State::Foreign {
        let local = dir.join(format!("{name}.local"));
        if !local.exists() {
            std::fs::rename(&path, &local)
                .with_context(|| format!("conservando el hook previo en {}", local.display()))?;
            preserved = true;
        }
    }

    std::fs::write(&path, script(name, &bin.to_string_lossy()))
        .with_context(|| format!("escribiendo {}", path.display()))?;
    make_executable(&path)?;
    Ok(preserved)
}

pub fn uninstall(dir: &Path, name: &str) -> Result<bool> {
    if state(dir, name) != State::Ours {
        return Ok(false);
    }
    std::fs::remove_file(dir.join(name))?;
    let local = dir.join(format!("{name}.local"));
    if local.exists() {
        std::fs::rename(&local, dir.join(name))?;
    }
    Ok(true)
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(p)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(p, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_p: &Path) -> Result<()> {
    Ok(()) // en Windows git usa la extensión y el shebang de Git Bash
}

/// Ruta absoluta del ejecutable actual, que es lo que se escribe en el hook.
pub fn self_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("stopbro"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_script_lleva_el_marcador_y_la_escotilla() {
        let s = script("pre-commit", "/usr/bin/stopbro");
        assert!(s.contains(MARKER));
        assert!(s.contains("STOPBRO_SKIP"));
        assert!(s.contains("hook pre-commit"));
    }

    #[test]
    fn commit_msg_recibe_el_fichero() {
        assert!(script("commit-msg", "stopbro").contains("hook commit-msg \"$1\""));
    }

    #[test]
    fn instalar_conserva_un_hook_ajeno() {
        let d = std::env::temp_dir().join("stopbro-test-hooks");
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("pre-commit"), "#!/bin/sh\necho husky\n").unwrap();

        let preserved = install(&d, "pre-commit", Path::new("/usr/bin/stopbro")).unwrap();
        assert!(preserved);
        assert_eq!(state(&d, "pre-commit"), State::Ours);
        assert!(d.join("pre-commit.local").exists());

        uninstall(&d, "pre-commit").unwrap();
        let back = std::fs::read_to_string(d.join("pre-commit")).unwrap();
        assert!(back.contains("husky"));
        std::fs::remove_dir_all(&d).ok();
    }
}
