SHELL := /bin/sh

APP_NAME := Maozi
VERSION := $(shell sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
UNAME_S := $(shell uname -s)
UNAME_M := $(shell uname -m)

ifeq ($(UNAME_S),Darwin)
OS_TAG := macos
else ifeq ($(UNAME_S),Linux)
OS_TAG := linux
else
OS_TAG := $(UNAME_S)
endif

DIST_DIR ?= dist
TARGET_DIR ?= target
MACOS_BUNDLE := $(DIST_DIR)/$(APP_NAME).app
DMG_PATH := $(DIST_DIR)/$(APP_NAME)-$(VERSION)-$(UNAME_M).dmg
LINUX_STAGE_NAME := maozi-$(VERSION)-linux-$(UNAME_M)
TARBALL_PATH := $(DIST_DIR)/maozi-$(VERSION)-$(OS_TAG)-$(UNAME_M).tar.gz

.DEFAULT_GOAL := help

.PHONY: help all build check test bundle dmg tarball package install install-user uninstall uninstall-user demo demo-tree clean distclean

help:
	@printf '%s\n' \
		"Maozi build, packaging & install targets:" \
		"  make build           Build release binaries (maozi, maozi-ql)" \
		"  make bundle          Build Maozi.app (macOS) or staged Linux bundle in $(DIST_DIR)/" \
		"  make dmg             Build $(DMG_PATH) disk image (macOS)" \
		"  make tarball         Build $(TARBALL_PATH)" \
		"  make package         Build platform release image/archive in $(DIST_DIR)/" \
		"  make install         Install system-wide (/Applications on macOS, /usr/local on Linux)" \
		"  make install-user    Install user-local (~/Applications on macOS, ~/.local on Linux)" \
		"  make uninstall       Uninstall system-wide installation" \
		"  make uninstall-user  Uninstall user-local installation" \
		"  make demo            Generate demo file tree and launch Maozi GUI in it" \
		"  make demo-tree       Generate demo file tree and print its path (headless)" \
		"  make check           Run cargo check and clippy (-- -D warnings)" \
		"  make test            Run workspace tests (--locked)" \
		"  make clean           Remove $(DIST_DIR)/" \
		"  make distclean       Remove $(DIST_DIR)/ and $(TARGET_DIR)/"

all: build

build:
	cargo build --release --locked --target-dir "$(TARGET_DIR)" --bin maozi
	cargo build --release --locked --target-dir "$(TARGET_DIR)" -p maozi-quicklook --bin maozi-ql

check:
	cargo check --workspace --locked
	cargo clippy --workspace --all-targets --locked -- -D warnings

test:
	cargo test --workspace --locked

bundle: build
	@mkdir -p "$(DIST_DIR)"
ifeq ($(UNAME_S),Darwin)
	./scripts/install.sh --skip-build --target-dir "$(TARGET_DIR)" --app-dir "$(DIST_DIR)" --no-bin
else
	@rm -rf "$(DIST_DIR)/$(LINUX_STAGE_NAME)"
	./scripts/install.sh --skip-build --target-dir "$(TARGET_DIR)" --os linux --prefix "$(CURDIR)/$(DIST_DIR)/$(LINUX_STAGE_NAME)"
endif

dmg: bundle
ifneq ($(UNAME_S),Darwin)
	@echo "Error: 'make dmg' is only supported on macOS." >&2
	@exit 1
endif
	@set -eu; \
	dmg_stage=$$(mktemp -d); \
	trap 'rm -rf "$$dmg_stage"' EXIT; \
	cp -R "$(MACOS_BUNDLE)" "$$dmg_stage/"; \
	ln -s /Applications "$$dmg_stage/Applications"; \
	rm -f "$(DMG_PATH)"; \
	hdiutil create -volname "$(APP_NAME)" -srcfolder "$$dmg_stage" -ov -format UDZO "$(DMG_PATH)"
	@echo "Created DMG: $(DMG_PATH)"

tarball: bundle
ifeq ($(UNAME_S),Darwin)
	tar -C "$(DIST_DIR)" -czf "$(TARBALL_PATH)" "$(APP_NAME).app"
else
	tar -C "$(DIST_DIR)" -czf "$(TARBALL_PATH)" "$(LINUX_STAGE_NAME)"
endif
	@echo "Created tarball: $(TARBALL_PATH)"

ifeq ($(UNAME_S),Darwin)
package: dmg tarball
else
package: tarball
endif

install: build
	./scripts/install.sh --skip-build --target-dir "$(TARGET_DIR)"

install-user: build
	./scripts/install.sh --skip-build --target-dir "$(TARGET_DIR)" --user

uninstall:
	./scripts/install.sh --uninstall

uninstall-user:
	./scripts/install.sh --uninstall --user

demo:
	cargo run --locked -- --demo

demo-tree:
	cargo run --locked -- --demo-only

clean:
	rm -rf "$(DIST_DIR)"

distclean: clean
	rm -rf "$(TARGET_DIR)"
