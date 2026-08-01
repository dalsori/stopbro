BIN := target/release/stopbro

.DEFAULT_GOAL := help

.PHONY: help
help: ## muestra esta ayuda
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'

.PHONY: build
build: ## compila en modo release
	cargo build --release

.PHONY: install
install: ## instala stopbro en ~/.cargo/bin
	cargo install --path . --force --locked

.PHONY: test
test: ## ejecuta los tests
	cargo test

.PHONY: lint
lint: ## clippy sin tolerancia a avisos
	cargo clippy --all-targets -- -D warnings

.PHONY: fmt
fmt: ## formatea
	cargo fmt

.PHONY: check
check: fmt lint test ## todo lo que exige el pre-push

.PHONY: hooks
hooks: install ## instala los hooks de stopbro en este mismo repositorio
	stopbro init --force
