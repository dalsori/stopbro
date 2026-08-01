//! Cobertura, solo en el pre-push.

use crate::tool::{self, Via};
use regex::Regex;
use std::path::Path;

struct Probe {
    lang: &'static str,
    bin: &'static str,
    via: Via,
    args: &'static [&'static str],
    marker: &'static str,
    /// Extrae el porcentaje total de la salida.
    pat: &'static str,
}

static PROBES: &[Probe] = &[
    Probe {
        lang: "go",
        bin: "go",
        via: Via::Bin,
        args: &["test", "-cover", "./..."],
        marker: "go.mod",
        pat: r"coverage:\s+([0-9.]+)%",
    },
    Probe {
        lang: "rust",
        bin: "cargo",
        via: Via::Bin,
        args: &["llvm-cov", "--summary-only", "--quiet"],
        marker: "Cargo.toml",
        pat: r"TOTAL.*?([0-9.]+)%\s*$",
    },
    Probe {
        lang: "python",
        bin: "pytest",
        via: Via::Py,
        args: &["-q", "--cov", "--cov-report=term", "-p", "no:cacheprovider"],
        marker: "pyproject.toml",
        pat: r"(?m)^TOTAL\s+.*?([0-9.]+)%",
    },
    Probe {
        lang: "typescript",
        bin: "vitest",
        via: Via::Js,
        args: &["run", "--coverage", "--passWithNoTests"],
        marker: "package.json",
        pat: r"(?m)^All files\s*\|\s*([0-9.]+)",
    },
];

pub struct Measure {
    pub lang: &'static str,
    pub pct: f64,
}

/// Mide la cobertura del primer lenguaje reconocido. Devuelve `Err` con el
pub fn measure(root: &Path, langs: &[&str]) -> Result<Measure, String> {
    for p in PROBES {
        if !langs.contains(&p.lang) || !root.join(p.marker).exists() {
            continue;
        }
        if p.lang == "rust" && !tool::have("cargo-llvm-cov") {
            return Err("cargo-llvm-cov no está instalado".into());
        }
        let Some(mut argv) = tool::resolve(root, p.via, p.bin) else {
            continue;
        };
        argv.extend(p.args.iter().map(|s| s.to_string()));
        let out = tool::run(root, &argv).map_err(|e| e.to_string())?;
        let text = out.all();
        let re = Regex::new(p.pat).expect("patrón de cobertura inválido");
        let vals: Vec<f64> = re
            .captures_iter(&text)
            .filter_map(|c| c[1].parse::<f64>().ok())
            .collect();
        if vals.is_empty() {
            return Err(format!("{} no informó de cobertura", p.bin));
        }
        let pct = vals.iter().sum::<f64>() / vals.len() as f64;
        return Ok(Measure { lang: p.lang, pct });
    }
    Err("ningún lenguaje con cobertura medible".into())
}

#[cfg(test)]
mod tests {
    use regex::Regex;

    #[test]
    fn el_patron_de_go_saca_el_porcentaje() {
        let re = Regex::new(r"coverage:\s+([0-9.]+)%").unwrap();
        let t = "ok  	repo/internal/run	0.012s	coverage: 87.5% of statements";
        assert_eq!(&re.captures(t).unwrap()[1], "87.5");
    }

    #[test]
    fn el_patron_de_vitest_saca_el_total() {
        let re = Regex::new(r"(?m)^All files\s*\|\s*([0-9.]+)").unwrap();
        let t = "All files |   82.13 |    71.42 |";
        assert_eq!(&re.captures(t).unwrap()[1], "82.13");
    }
}
