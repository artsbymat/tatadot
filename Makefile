BINARY := tatadot
PREFIX ?= $(HOME)/.local
BINDIR ?= $(PREFIX)/bin
NATIVE_RUSTFLAGS := $(strip $(RUSTFLAGS) -C target-cpu=native)

.PHONY: help build install install-dev uninstall test lint check clean

help: ## Show available targets
	@echo "Usage: make <target> [BINDIR=~/.local/bin]"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-14s\033[0m %s\n", $$1, $$2}'

build: ## Build release binary optimized for this device's CPU
	RUSTFLAGS="$(NATIVE_RUSTFLAGS)" cargo build --release --locked

install: build ## Build native release and install binary into PATH ($(BINDIR))
	install -d "$(BINDIR)"
	install -m755 target/release/$(BINARY) "$(BINDIR)/$(BINARY)"
	@echo "Installed $(BINARY) -> $(BINDIR)/$(BINARY)"
	@case ":$$PATH:" in \
		*":$(BINDIR):"*) ;; \
		*) echo "Warning: $(BINDIR) is not in your PATH. Add 'export PATH=\"$(BINDIR):\$$PATH\"' to your shell rc." ;; \
	esac

install-dev: ## Build debug binary (faster) and install into $(BINDIR)
	cargo build --locked
	install -d "$(BINDIR)"
	install -m755 target/debug/$(BINARY) "$(BINDIR)/$(BINARY)"
	@echo "Installed debug $(BINARY) -> $(BINDIR)/$(BINARY)"

uninstall: ## Remove installed binary from $(BINDIR)
	rm -f "$(BINDIR)/$(BINARY)"
	@echo "Removed $(BINDIR)/$(BINARY)"

test: ## Run unit and integration tests
	cargo test

lint: ## Run clippy with warnings denied
	cargo clippy --all-targets -- -D warnings

check: lint test ## Run lint and full test suite

clean: ## Clean build artifacts
	cargo clean
