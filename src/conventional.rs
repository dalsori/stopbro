//! Validación de Conventional Commits.

use crate::config::CommitCfg;
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct Commit {
    pub kind: String,
    pub scope: Option<String>,
    pub breaking: bool,
    pub subject: String,
    pub body: String,
}

#[derive(Debug)]
pub struct Problem {
    pub msg: String,
    /// Qué escribir en su lugar. Lo más útil del error.
    pub hint: Option<String>,
}

fn header_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^(?P<type>[a-zA-Z]+)(?:\((?P<scope>[^)]*)\))?(?P<bang>!)?:\s(?P<subject>.+)$")
            .expect("regex de cabecera inválida")
    })
}

/// Quita los comentarios que git añade al fichero del mensaje y las líneas
pub fn clean(raw: &str) -> String {
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with("diff --git ") {
            break;
        }
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

/// Mensajes que git genera solo y que no se deben validar.
pub fn is_exempt(msg: &str) -> bool {
    let m = msg.trim_start();
    m.starts_with("Merge ")
        || m.starts_with("Revert \"")
        || m.starts_with("fixup!")
        || m.starts_with("squash!")
        || m.starts_with("amend!")
        || m.is_empty()
}

pub fn validate(raw: &str, cfg: &CommitCfg) -> Result<Commit, Vec<Problem>> {
    let msg = clean(raw);
    let mut problems = Vec::new();

    let (header, body) = match msg.split_once('\n') {
        Some((h, b)) => (h.trim_end(), b.trim()),
        None => (msg.as_str(), ""),
    };

    let Some(c) = header_re().captures(header) else {
        return Err(vec![Problem {
            msg: format!("«{header}» no sigue el formato de Conventional Commits"),
            hint: Some(format!(
                "Debe ser:\n  tipo(ámbito): descripción\n\nPor ejemplo:\n  feat(auth): iniciar sesión con Google\n\nTipos válidos: {}",
                cfg.types.join(", ")
            )),
        }]);
    };

    let kind = c["type"].to_string();
    let scope = c.name("scope").map(|m| m.as_str().to_string());
    let subject = c["subject"].trim().to_string();
    let breaking = c.name("bang").is_some() || msg.contains("BREAKING CHANGE");

    if !cfg.types.iter().any(|t| t == &kind) {
        let lower = kind.to_lowercase();
        let near = cfg
            .types
            .iter()
            .find(|t| **t == lower || lower.starts_with(t.as_str()));
        problems.push(Problem {
            msg: format!("tipo «{kind}» desconocido"),
            hint: Some(match near {
                Some(t) => format!("¿querías decir «{t}»?"),
                None => format!("tipos válidos: {}", cfg.types.join(", ")),
            }),
        });
    }

    if cfg.require_scope && scope.as_deref().unwrap_or("").is_empty() {
        problems.push(Problem {
            msg: "falta el ámbito".into(),
            hint: Some(format!("{kind}(ámbito): {subject}")),
        });
    }

    if let Some(s) = &scope
        && !cfg.scopes.is_empty()
        && !cfg.scopes.iter().any(|x| x == s)
    {
        problems.push(Problem {
            msg: format!("ámbito «{s}» no permitido"),
            hint: Some(format!("ámbitos válidos: {}", cfg.scopes.join(", "))),
        });
    }

    if subject.is_empty() {
        problems.push(Problem {
            msg: "la descripción está vacía".into(),
            hint: None,
        });
    }
    if header.chars().count() > cfg.max_subject {
        problems.push(Problem {
            msg: format!(
                "la primera línea tiene {} caracteres (máximo {})",
                header.chars().count(),
                cfg.max_subject
            ),
            hint: Some("lo que no cabe va en el cuerpo, tras una línea en blanco".into()),
        });
    }
    if subject.ends_with('.') {
        problems.push(Problem {
            msg: "la descripción no debe terminar en punto".into(),
            hint: None,
        });
    }
    if subject
        .chars()
        .next()
        .map(|c| c.is_uppercase())
        .unwrap_or(false)
    {
        problems.push(Problem {
            msg: "la descripción empieza en mayúscula".into(),
            hint: Some(format!(
                "{kind}{}: {}{}",
                scope.as_ref().map(|s| format!("({s})")).unwrap_or_default(),
                subject.chars().next().unwrap().to_lowercase(),
                subject.chars().skip(1).collect::<String>()
            )),
        });
    }

    if !body.is_empty() && !msg.contains("\n\n") {
        problems.push(Problem {
            msg: "falta la línea en blanco entre la cabecera y el cuerpo".into(),
            hint: None,
        });
    }

    if problems.is_empty() {
        Ok(Commit {
            kind,
            scope,
            breaking,
            subject,
            body: body.to_string(),
        })
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> CommitCfg {
        CommitCfg::default()
    }

    #[test]
    fn acepta_un_mensaje_correcto() {
        let c = validate("feat(auth): login with Google", &cfg()).unwrap();
        assert_eq!(c.kind, "feat");
        assert_eq!(c.scope.as_deref(), Some("auth"));
        assert!(!c.breaking);
    }

    #[test]
    fn rechaza_texto_libre() {
        let e = validate("login arreglado", &cfg()).unwrap_err();
        assert!(e[0].hint.as_ref().unwrap().contains("feat(auth)"));
    }

    #[test]
    fn detecta_breaking_change_por_bang_y_por_pie() {
        assert!(
            validate("feat(api)!: cambia el contrato", &cfg())
                .unwrap()
                .breaking
        );
        assert!(
            validate(
                "feat(api): cambia el contrato\n\nBREAKING CHANGE: adiós v1",
                &cfg()
            )
            .unwrap()
            .breaking
        );
    }

    #[test]
    fn sugiere_el_tipo_en_minusculas() {
        let e = validate("Feat: algo", &cfg()).unwrap_err();
        assert!(
            e.iter()
                .any(|p| p.hint.as_deref() == Some("¿querías decir «feat»?"))
        );
    }

    #[test]
    fn separa_cabecera_y_cuerpo() {
        let c = validate(
            "feat(api): añadir paginación\n\npor qué: la lista crecía sin fin",
            &cfg(),
        )
        .unwrap();
        assert_eq!(c.subject, "añadir paginación");
        assert!(c.body.starts_with("por qué:"));
    }

    #[test]
    fn ignora_comentarios_de_git() {
        let c = validate("fix(api): token refresh\n# esto es un comentario", &cfg()).unwrap();
        assert_eq!(c.subject, "token refresh");
    }

    #[test]
    fn los_merges_no_se_validan() {
        assert!(is_exempt("Merge branch 'main' into feature"));
        assert!(is_exempt("fixup! feat: algo"));
    }

    #[test]
    fn exige_linea_en_blanco_antes_del_cuerpo() {
        let e = validate("feat(a): x\ncuerpo pegado", &cfg()).unwrap_err();
        assert!(e.iter().any(|p| p.msg.contains("línea en blanco")));
    }
}
