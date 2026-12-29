#!/usr/bin/env python3
"""Request every https link of some Markdown files.

Usage: check_links.py <file.md> [<file.md> ...]

Prints each link that does not answer 200, with its status (000: no answer) and
exits 1. A 429 or a missing answer is tried again alone first. A 401 is listed
but does not fail: the page exists and wants a login (an MCP endpoint quoted in
an example). A 200 only says that the page exists, not that it still says what
the document cites.

The link is what GitHub renders for a bare URL: trailing `?!.,:*_~` left out, a
`;` kept (so `https://...;` is a broken link).

Exits 2 when no link could be read. Needs curl.
"""

import os
import re
import subprocess
import sys
import tempfile
import time

LINK = re.compile(r"https://[^\s)>,`\"]*")


def statuses(urls, parallel):
    with tempfile.NamedTemporaryFile("w", suffix=".curl", delete=False) as config:
        for url in urls:
            config.write(f'url = "{url}"\noutput = "{os.devnull}"\n')
    try:
        out = subprocess.run(
            ["curl", "-K", config.name, "-sS", "-Z", "--parallel-max", str(parallel), "-L"]
            + ["-A", "Mozilla/5.0", "--max-time", "60", "-w", "%{http_code} %{url}\n"],
            capture_output=True,
            text=True,
        ).stdout
    finally:
        os.unlink(config.name)
    # A URL curl said nothing about got no answer either.
    found = dict.fromkeys(urls, "000")
    for line in out.splitlines():
        code, _, url = line.partition(" ")
        if url in found:
            found[url] = code
    return found


def main(argv):
    urls = set()
    for path in argv[1:]:
        try:
            with open(path, encoding="utf-8") as handle:
                text = handle.read()
        except OSError as error:
            print(f"nothing checked: {error}")
            return 2
        urls |= {u.rstrip("?!.,:;*_~") for u in LINK.findall(text)}
    urls = sorted(u for u in urls if "." in u)
    if not urls:
        print(__doc__ if len(argv) < 2 else "nothing checked: no https link in these files")
        return 2
    found = statuses(urls, 6)
    again = [u for u, code in found.items() if code in ("000", "429")]
    if again:
        time.sleep(2)
        for url in again:
            found.update(statuses([url], 1))
    broken = 0
    for url, code in sorted(found.items()):
        if code != "200":
            broken += code != "401"
            print(f"{code} {url}")
    print(f"{len(urls)} link(s), {broken} to explain or replace")
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
