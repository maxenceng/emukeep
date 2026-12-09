.DEFAULT_GOAL := help

# Zensical is 0.x and ignores an unknown plugin silently, so a bump is a deliberate edit
# (claude-tools spring-ddd template, ADR 0019).
ZENSICAL_VERSION := 0.0.73
ZENSICAL := uvx zensical==$(ZENSICAL_VERSION)

.PHONY: help docs docs-serve

help: ## List the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-12s %s\n", $$1, $$2}'

docs: ## Build the docs into site/, failing on a broken link or anchor
	$(ZENSICAL) build

docs-serve: ## Serve the docs on localhost with reload
	$(ZENSICAL) serve
