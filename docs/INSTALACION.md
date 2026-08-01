# Instalación

## 1. Instalar

Con [Rust](https://rustup.rs) 1.85 o superior:

```bash
cargo install --git https://github.com/dalsori/stopbro --locked
stopbro --version
```

O baja el binario de la
[última versión](https://github.com/dalsori/stopbro/releases/latest), hazlo
ejecutable y ponlo en el `PATH`.

Si `stopbro` no aparece, añade `~/.cargo/bin` al `PATH`:

```bash
echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.zshrc   # o ~/.bashrc
```

## 2. Activarlo en un proyecto

```bash
cd tu-proyecto
stopbro init
```

Crea `.stopbro.toml` e instala los hooks de git. A partir de ahí no hay que
aprender ningún comando nuevo: `git commit` de siempre ya pasa por stopbro.

Si el repositorio ya tenía un hook de otra herramienta (husky, pre-commit de
Python…), no se pierde: se conserva y se ejecuta primero.

Para revertirlo: `stopbro init --uninstall`.

## 3. Ver qué falta

```bash
stopbro doctor
```

Lista las herramientas que stopbro puede usar, cuáles no están instaladas y
cómo instalarlas. `stopbro doctor --install` las instala preguntando antes.

Nada de esto es obligatorio: sin ninguna herramienta extra, stopbro ya valida
el mensaje del commit y busca secretos. Cada herramienta que añadas amplía lo
que puede comprobar.

| Herramienta | Para qué | Instalación |
|---|---|---|
| gitleaks | secretos | `go install github.com/zricethezav/gitleaks/v8@latest` |
| semgrep | SAST | `pip install semgrep` |
| osv-scanner | dependencias | [github.com/google/osv-scanner](https://github.com/google/osv-scanner) |
| trivy | dependencias (pre-push) | [aquasecurity.github.io/trivy](https://aquasecurity.github.io/trivy) |
| ollama | revisión con IA en local | [ollama.com/download](https://ollama.com/download) |

Las herramientas de cada lenguaje (eslint, prettier, ruff, clippy, gofmt…)
salen del propio proyecto.

## 4. Revisión con IA (opcional)

```bash
ollama pull qwen2.5-coder:1.5b
stopbro config set ai true
stopbro config set ai_cfg.model "qwen2.5-coder:1.5b"
stopbro config set ai_cfg.block_on never
```

Con ollama el código no sale de tu máquina. Para un proveedor en la nube, la
clave se lee de una variable de entorno:

```bash
export ANTHROPIC_API_KEY=...
stopbro config set ai_cfg.provider anthropic
```

## Requisitos

- git
- Rust 1.85+ solo para compilar
- Linux, macOS y Windows (en Windows los hooks van por Git Bash)

## Desinstalar

```bash
stopbro init --uninstall    # quita los hooks del repositorio
rm .stopbro.toml
cargo uninstall stopbro
```
