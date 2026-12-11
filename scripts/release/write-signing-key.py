#!/usr/bin/env python3
"""Write the release signing key from the environment to a file.

Reads SIGNING_KEY (the OPENOMSI_UPDATE_SIGNING_KEY secret) and writes it
as a PEM file at the path given as the only argument, with mode 600.

Tolerates the ways a PEM gets mangled when pasted through a phone:
literal \\n instead of line breaks, everything on one line, surrounding
quotes or whitespace. Content that is not a PEM private key at all is
written through unchanged, so openssl reports the real problem.

The key itself is never printed.
"""
import os
import re
import sys


def normalize(raw: str) -> str:
    text = raw.strip().strip('"').strip("'").strip()
    text = text.replace("\\r\\n", "\n").replace("\\n", "\n").replace("\r\n", "\n")
    m = re.search(
        r"-----BEGIN ([A-Z ]*PRIVATE KEY)-----(.*?)-----END \1-----",
        text,
        re.DOTALL,
    )
    if not m:
        return text + "\n"  # let openssl report the real problem
    label, body = m.group(1), re.sub(r"\s+", "", m.group(2))
    lines = [body[i : i + 64] for i in range(0, len(body), 64)]
    return "\n".join([f"-----BEGIN {label}-----", *lines, f"-----END {label}-----"]) + "\n"


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: write-signing-key.py <output.pem>", file=sys.stderr)
        return 2
    raw = os.environ.get("SIGNING_KEY", "")
    if not raw.strip():
        print("::error::the secret OPENOMSI_UPDATE_SIGNING_KEY is missing")
        return 1
    fd = os.open(sys.argv[1], os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(fd, 0o600)  # in case the file already existed with wider mode
    with os.fdopen(fd, "w") as f:
        f.write(normalize(raw))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
