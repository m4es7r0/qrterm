# Shortcuts for building and running qrterm.
#
#   make run URL=https://example.com
#   make run URL=https://example.com ARGS="-i -e h"
#   echo https://example.com | make run

# rustup's default location, so make works even in shells that never sourced ~/.cargo/env.
export PATH := $(HOME)/.cargo/bin:$(PATH)

BIN  := target/release/qrterm
URL  ?=
ARGS ?=

.DEFAULT_GOAL := help
.PHONY: help build release run demo test fmt lint check install uninstall clean

help: ## Show this list
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  make %-10s %s\n", $$1, $$2}'

build: ## Debug build
	cargo build

release: ## Optimized build into target/release/qrterm
	cargo build --release --locked

run: release ## Print a QR code: make run URL=<link> [ARGS="-i -a ..."], pipe the link in, or omit it for interactive mode
	@$(BIN) $(ARGS) $(if $(URL),'$(URL)')

demo: release ## Print QR codes for a sample link in every style
	@for flags in "" "-i" "-a"; do echo "== qrterm $$flags https://example.com"; $(BIN) $$flags https://example.com; done

test: ## Run tests
	cargo test --locked

fmt: ## Format the code
	cargo fmt

lint: ## Same checks as CI: formatting and clippy
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings

check: lint test ## lint + test

install: ## Install qrterm into ~/.cargo/bin
	cargo install --path . --locked

uninstall: ## Remove qrterm from ~/.cargo/bin
	cargo uninstall qrterm

clean: ## Remove build output
	cargo clean
