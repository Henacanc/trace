.PHONY: build install clean

build:
	go build -o synapse-mcp .

install: build
	cp synapse-mcp /usr/local/bin/synapse-mcp

clean:
	rm -f synapse-mcp
