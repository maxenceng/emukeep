.DEFAULT_GOAL := help

# Zensical is 0.x and ignores an unknown plugin silently, so a bump is a deliberate edit
# (claude-tools spring-ddd template, ADR 0019).
ZENSICAL_VERSION := 0.0.73
ZENSICAL := uvx zensical==$(ZENSICAL_VERSION)

# Same pins as .github/actions/release-tools/action.yml; the zig and cargo-zigbuild versions
# are pinned there, the base image is pinned here.
RELEASE_TARGET := x86_64-unknown-linux-gnu
GLIBC_FLOOR := 2.31
# glibc 2.31, pinned by tag and digest.
BULLSEYE_IMAGE := debian:bullseye@sha256:6f519a81440354a85eb592c5f32109ab80605f6b892455983a6f618bf87fabe9
RELEASE_BIN := target/$(RELEASE_TARGET)/release/emukeep

.PHONY: help docs docs-serve build test fmt lint check-pins release smoke check-real check-real-test try verify ci

help: ## List the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-16s %s\n", $$1, $$2}'

docs: ## Build the docs into site/, failing on a broken link or anchor
	$(ZENSICAL) build

docs-serve: ## Serve the docs on localhost with reload
	$(ZENSICAL) serve

build: ## Build every crate (debug)
	cargo build --workspace --all-targets --locked

test: ## Run every test
	cargo test --workspace --locked

fmt: ## Format the code (rewrites files; verify uses the check form via lint)
	cargo fmt --all

# What a test may do and shipped code may not. Clippy's own `allow-*-in-tests` settings miss a helper
# function in `tests/`, and `disallowed_methods` has none, so the tests get a pass of their own.
# An example is shipped code: people copy it.
TEST_ALLOWS := -A clippy::expect_used -A clippy::panic -A clippy::disallowed_methods

lint: ## Fail on a format diff or a clippy warning
	cargo fmt --all --check
	cargo clippy --workspace --lib --bins --examples --locked -- -D warnings
	cargo clippy --workspace --all-targets --locked -- -D warnings $(TEST_ALLOWS)

check-pins: ## Fail when rust-toolchain.toml and Cargo.toml rust-version differ
	scripts/check-toolchain-pin.sh

release: ## Build the release binary with cargo-zigbuild against glibc 2.31 (needs zig and cargo-zigbuild)
	cargo zigbuild --release --locked -p emukeep --target $(RELEASE_TARGET).$(GLIBC_FLOOR)

smoke: ## Run the release binary built by `make release` on debian:bullseye (needs docker)
	BULLSEYE_IMAGE=$(BULLSEYE_IMAGE) scripts/smoke-glibc-floor.sh $(RELEASE_BIN)

check-real: ## By hand: doctor and apply on the emulators installed here, on decoy homes (TARGETS="cemu ryubing=/path")
	cargo build -p emukeep --locked
	scripts/check-real-emulators.sh $(TARGETS)

check-real-test: ## By hand: show that check-real passes and fails, on stand-ins only
	cargo build -p emukeep --locked
	scripts/test-check-real-emulators.sh

try: ## Run emukeep on a throwaway home, away from yours (ARGS="apply --dry-run", FRESH=1 for a new home)
	@cargo build -q -p emukeep --locked
	@scripts/try-emukeep.sh $(if $(FRESH),--fresh) $(ARGS)

verify: check-pins lint build test ## Pins, lint, build and test: what every change must pass

ci: verify release smoke ## verify, then the glibc 2.31 build and its bullseye run: what CI runs
