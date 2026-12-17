PROFILE ?= debug
LUCH := target/luch-src/luch-kms
.PHONY: build gui helper test test-helper prepare
build: gui helper

gui:
	cargo build --locked $(if $(filter release,$(PROFILE)),--release)

prepare:
	python3 capture/prepare.py

helper: prepare
	cargo build --release --manifest-path $(LUCH)/Cargo.toml --target-dir target/luch

test-helper: prepare
	cargo test --manifest-path $(LUCH)/Cargo.toml --target-dir target/luch

test:
	cargo test --locked --no-default-features --lib
