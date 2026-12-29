SHELL := /bin/bash

HOST_ARCH := $(shell uname -m)
ifeq ($(HOST_ARCH),arm64)
  MAC_TARGET ?= aarch64-apple-darwin
else
  MAC_TARGET ?= x86_64-apple-darwin
endif

BIN_NAME := ikuai-group-switch
RELEASE_BIN := target/release/$(BIN_NAME)
VERSION_CODE ?= 1

.DEFAULT_GOAL := mac
.PHONY: help mac mac-bin mac-app check run clean

help:
	@echo "macOS build targets:"
	@echo "  make mac        Build $(RELEASE_BIN) and package dist/IGSwitch.app"
	@echo "  make mac-bin    Build $(RELEASE_BIN)"
	@echo "  make mac-app    Package dist/IGSwitch.app and zip ($(MAC_TARGET))"
	@echo "  make check      Run cargo fmt, clippy (-D warnings), and locked tests"
	@echo "  make run        Build and run $(RELEASE_BIN)"
	@echo "  make clean      Remove dist/ and $(RELEASE_BIN)"

mac: mac-bin mac-app

mac-bin:
	cargo build --release --locked --bin $(BIN_NAME)

mac-app:
	./release/macos/package.sh "$(MAC_TARGET)" "$(VERSION_CODE)"

check:
	./release/common/check.sh

run: mac-bin
	./$(RELEASE_BIN)

clean:
	rm -rf dist "$(RELEASE_BIN)"
