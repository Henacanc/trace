.PHONY: build install clean

build:
	go build -trimpath -o trace-mcp .

install: build
	install -m 0755 trace-mcp /usr/local/bin/trace-mcp

clean:
	go clean
	$(RM) trace-mcp
