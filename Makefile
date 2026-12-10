.PHONY: build install dev serve-ui clean

build:
	cargo build --release

install: build
	cp target/release/synapse /usr/local/bin/synapse

dev:
	cargo build

serve-ui:
	synapse serve

clean:
	cargo clean
