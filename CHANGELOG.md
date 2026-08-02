# Cambios

## 0.1.1

- La auditoría de dependencias de JavaScript usa el gestor del proyecto:
  npm, pnpm, yarn (classic y berry) o bun.
- `doctor` y `plugins` solo piden las herramientas que el proyecto usa y
  sugieren la orden de instalación de su gestor (`pnpm add -D`,
  `uv tool install`…).
- Los comandos personalizados de `.stopbro.toml` se resuelven donde el
  lenguaje busca los suyos (`node_modules/.bin`, `.venv/bin`, `vendor/bin`).

## 0.1.0

Primera versión.

- Hooks de git (`pre-commit`, `commit-msg`, `pre-push`) con `stopbro init`.
- Validación de Conventional Commits.
- Formato, lint con corrección automática, compilación y tests para
  TypeScript/JS, React, Vue, Python, Rust, Go, PHP, Java, Kotlin y C#.
- Análisis de seguridad: secretos, gitleaks, semgrep y auditoría de
  dependencias.
- Revisión opcional del diff con IA (ollama, Anthropic, OpenAI, Gemini).
- `doctor`, `config`, `plugins`, `security --json`, `ai --json`, `update`.
- Cobertura y benchmarks en el pre-push.
