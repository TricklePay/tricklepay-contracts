# soroban-sdk requires wasm32v1-none on Rust 1.82+; wasm32-unknown-unknown
# enables wasm features the Soroban environment does not support.
WASM_TARGET := wasm32v1-none
WASM := target/$(WASM_TARGET)/release/tricklepay_stream.wasm

.PHONY: all check build wasm test fmt fmt-check lint audit clean deploy check-manifest check-audit-scope check-markdown-links test-markdown-links snapshot help docs check-release-overflow test-release-overflow test-deployment-scripts test-diff-interface test-release-tag test-wasm-size test-audit-scope install-hooks typos machete

# help is the default target; running plain `make` lists available targets.
.DEFAULT_GOAL := help

# Check the release overflow setting and the built contract interface.
# Use this before opening a pull request.
all check: check-release-overflow check-manifest fmt-check lint test check-audit-scope audit
	./scripts/diff-interface.sh

release-check: ## Verify release readiness: manifest, build locked, hash, and changelog.
	@set -e; \
	echo "Checking manifest..."; \
	cargo metadata --no-deps --locked > /dev/null; \
	echo "Building with locked dependencies..."; \
	cargo build --locked --release --target "$(WASM_TARGET)" > /dev/null; \
	echo "Computing WASM hash..."; \
	if command -v sha256sum >/dev/null 2>&1; then \
		hash=$$(sha256sum "$(WASM)" | awk '{print $$1}'); \
	elif command -v shasum >/dev/null 2>&1; then \
		hash=$$(shasum -a 256 "$(WASM)" | awk '{print $$1}'); \
	else \
		echo "Error: install sha256sum or shasum to compute the WASM SHA-256 hash." >&2; \
		exit 1; \
	fi; \
	printf 'WASM Hash: sha256:%s\n' "$$hash"; \
	echo "Verifying CHANGELOG has entry for version..."; \
	version=$$(grep -m 1 '^## \[' CHANGELOG.md | sed 's/## \[//;s/\].*//' | head -1); \
	if [ -z "$$version" ] || [ "$$version" = "Unreleased" ]; then \
		echo "Error: CHANGELOG.md must have a release version entry (not [Unreleased])." >&2; \
		exit 1; \
	fi; \
	echo "Release version in CHANGELOG: $$version"; \
	echo "✓ All release checks passed"

check-release-overflow: ## Verify [profile.release] sets overflow-checks = true in Cargo.toml.
	./scripts/check-release-overflow.sh

test-release-overflow: ## Run unit tests for scripts/check-release-overflow.sh.
	python3 scripts/test_check_release_overflow.py

check-manifest: ## Verify Cargo manifests parse without resolving remote dependencies.
	cargo metadata --no-deps --locked

check-audit-scope: ## Verify AUDIT_READINESS.md lists every public entry point and its test module.
	python3 scripts/check-audit-scope.py

check-markdown-links: ## Check relative Markdown files and heading anchors.
	python3 scripts/check-markdown-links.py

test-markdown-links: ## Run unit tests for scripts/check-markdown-links.py.
	python3 scripts/test_check_markdown_links.py

test-deployment-scripts: ## Run unit tests for scripts/deploy.sh and scripts/verify-deployment.sh.
	python3 scripts/test_deployment_scripts.py

test-diff-interface: ## Run unit tests for scripts/diff-interface.sh.
	python3 scripts/test_diff_interface.py

test-audit-scope: ## Run unit tests for scripts/check-audit-scope.py.
	python3 scripts/test_check_audit_scope.py

test-wasm-size: ## Run unit tests for scripts/check-wasm-size.sh.
	python3 scripts/test_check_wasm_size.py

test-release-tag: ## Run unit tests for scripts/release-tag.sh.
	python3 scripts/test_release_tag.py

snapshot: wasm ## Regenerate the checked-in contract interface snapshot.
	stellar contract info interface --wasm $(WASM) --output rust > docs/interface.txt

# Native debug build.
build: ## Native debug build.
	cargo build --locked

wasm: ## Optimised WASM artifact for deployment.
	cargo build --locked --release --target $(WASM_TARGET)
	@echo "built $(WASM)"

.PHONY: wasm-hash
wasm-hash: ## Build the WASM with the locked dependencies and print its SHA-256 hash.
	@set -eu; \
	cargo build --locked --release --target "$(WASM_TARGET)"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		hash=$$(sha256sum "$(WASM)" | awk '{print $$1}'); \
	elif command -v shasum >/dev/null 2>&1; then \
		hash=$$(shasum -a 256 "$(WASM)" | awk '{print $$1}'); \
	else \
		echo "Error: install sha256sum or shasum to compute the WASM SHA-256 hash." >&2; \
		exit 1; \
	fi; \
	printf 'sha256:%s\n' "$$hash"

size: wasm ## Report the compiled contract's WASM size (builds it first if needed).
	@echo "$(WASM): $$(wc -c < $(WASM) | tr -d ' ') bytes ($$(du -h $(WASM) | cut -f1))"

.PHONY: size-budget
size-budget: wasm ## Fail when the compiled WASM exceeds wasm-size-budget.txt.
	./scripts/check-wasm-size.sh

test: ## Run the full test suite.
	cargo test --locked

mutants: ## Run mutation testing on pure modules (vesting.rs and status.rs).
	cargo mutants --package tricklepay-stream --file contracts/stream/src/vesting.rs --file contracts/stream/src/status.rs

coverage: ## Generate test coverage reports using cargo-llvm-cov.
	cargo llvm-cov --locked

coverage-html: ## Generate HTML test coverage report and open in browser.
	cargo llvm-cov --locked --open

fmt: ## Format the workspace in place.
	cargo fmt

fmt-check: ## Verify formatting without modifying files (used in CI).
	cargo fmt --check

lint: ## Lint every target and treat warnings as errors.
	cargo clippy --locked --all-targets -- -D warnings

install-hooks: ## Install optional Git pre-commit hooks (opt-in).
	./scripts/install-hooks.sh

.PHONY: lint-scripts
lint-scripts: ## Check shell syntax and lint scripts with ShellCheck.
	@set -e; for script in scripts/*.sh; do bash -n "$$script"; done
	@if ! command -v shellcheck >/dev/null 2>&1; then \
		echo "Error: ShellCheck is required. Install it with 'brew install shellcheck' or 'apt install shellcheck'." >&2; \
	else \
		shellcheck scripts/*.sh; \
	fi

.PHONY: docs
docs: ## Build crate documentation, treating warnings as errors.
	RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps

audit: ## Audit dependencies for known vulnerabilities.
	cargo audit --deny warnings

deny: ## Check licenses, bans, and sources with cargo-deny.
	cargo deny check

typos: ## Check spelling in code, comments and Markdown (config in _typos.toml).
	@command -v typos >/dev/null 2>&1 || { echo "Error: typos is required. Install a prebuilt binary from https://github.com/crate-ci/typos/releases or run 'cargo install typos-cli'." >&2; exit 1; }
	typos

machete: ## Report dependencies that no source file uses.
	@command -v cargo-machete >/dev/null 2>&1 || { echo "Error: cargo-machete is required. Install a prebuilt binary from https://github.com/bnjbvr/cargo-machete/releases or run 'cargo install cargo-machete'." >&2; exit 1; }
	cargo machete

clean: ## Remove build artifacts.
	cargo clean

deploy: ## Build, install, and deploy to testnet. Pass an identity: make deploy IDENTITY=alice
ifndef IDENTITY
	$(error IDENTITY is undefined. Please provide an identity argument (e.g. make deploy IDENTITY=alice))
endif
	./scripts/deploy.sh $(IDENTITY)

verify-deployment: ## Compare a deployed contract's WASM with a local build.
	@if [ -z "$(CONTRACT_ID)" ] || [ -z "$(NETWORK)" ]; then \
		echo "Usage: make verify-deployment CONTRACT_ID=C... NETWORK=testnet" >&2; \
		exit 2; \
	fi
	./scripts/verify-deployment.sh "$(CONTRACT_ID)" "$(NETWORK)"

help: ## Show this help message.
	@echo "Usage: make <target>"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*##' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*##"}; {printf "  %-14s %s\n", $$1, $$2}'
