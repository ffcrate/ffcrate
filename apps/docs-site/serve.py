#!/usr/bin/env python3
"""Serve the static FFCrate documentation locally with text and Markdown types."""

import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class DocsHandler(SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    extensions_map = {
        **SimpleHTTPRequestHandler.extensions_map,
        ".txt": "text/plain; charset=utf-8",
        ".md": "text/markdown; charset=utf-8",
        ".mjs": "text/javascript; charset=utf-8",
        ".wasm": "application/wasm",
    }


class PreviewServer(ThreadingHTTPServer):
    request_queue_size = 128


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", nargs="?", type=Path, default=Path("target/docs-site"))
    parser.add_argument("--port", type=int, default=4392)
    args = parser.parse_args()
    if not (args.directory / "index.html").is_file():
        parser.error(f"Build the documentation first. Missing {args.directory / 'index.html'}")
    handler = partial(DocsHandler, directory=args.directory)
    with PreviewServer(("127.0.0.1", args.port), handler) as server:
        print(f"FFCrate docs at http://127.0.0.1:{server.server_port}/", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
