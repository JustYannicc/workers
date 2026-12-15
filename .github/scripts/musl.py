"""Build one worker at an exact commit. The source tree runs only in disposable containers."""
import argparse
import hashlib
from pathlib import Path
import platform
import re
import struct
import subprocess
import tempfile
import uuid

TARGET = "x86_64-unknown-linux-musl"
BUILD_IMAGE = "docker.io/library/rust:1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85"
MUSL_TOOLS = "1.2.3-1"
MUSL_SNAPSHOT = "20261212T000000Z"
UI_IMAGE = "docker.io/library/node:24-bookworm-slim@sha256:115c0283a4266dd3efe6c0cd3841738842d8fd66fb8b4fd2eebbaee2ff7d27b8"
PNPM = "pnpm@11.13.1+sha512.b2fc7683b8a6525414e7d13e1ba28caaddde96bf66ec540bfaeb7e702b81f3e0be4d1f295edf7f9fe0396740a8dce4509c582ddf79891f4543fea32d37645f25"


def validate(worker, source):
    if not re.fullmatch(r"[a-z][a-z0-9-]{0,62}", worker):
        raise ValueError("expected a worker name")
    if not re.fullmatch(r"[0-9a-f]{40}", source):
        raise ValueError("expected a full lowercase source commit")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check_source(git, source):
    if subprocess.check_output([*git, "rev-parse", "--verify", source + "^{commit}"], text=True).strip() != source:
        raise ValueError("expected a commit")
    # Only refs fetched from refs/heads/* qualify, never tags or pull requests.
    branches = subprocess.check_output([*git, "for-each-ref", "--contains", source, "--format=%(refname)",
                                        "refs/remotes/origin/"], text=True)
    if not branches.strip():
        raise ValueError("source must belong to a branch of this repository")


def check_binary(binary):
    # Parse ELF64 headers as data, without loading the build output. Static
    # PIE can have PT_DYNAMIC but must have neither PT_INTERP nor DT_NEEDED.
    with binary.open("rb") as file:
        size = binary.stat().st_size

        def read(offset, count):
            if offset + count > size:
                raise ValueError("truncated ELF")
            file.seek(offset)
            return file.read(count)

        head = read(0, 64)
        kind, machine = struct.unpack_from("<HH", head, 16)
        if head[:7] != b"\x7fELF\x02\x01\x01" or machine != 62 or kind not in (2, 3):
            raise ValueError("expected an x86-64 Linux executable")
        offset, = struct.unpack_from("<Q", head, 32)
        width, count = struct.unpack_from("<HH", head, 54)
        if width != 56 or not 0 < count <= 256:
            raise ValueError("invalid program header table")
        executable = False
        for i in range(count):
            typ, flags, start, _, _, length, _, _ = struct.unpack("<IIQQQQQQ", read(offset + width*i, width))
            if start + length > size:
                raise ValueError("invalid segment")
            if typ == 1 and flags & 1 and length:
                executable = True
            if typ == 3:
                raise ValueError("unexpected dynamic interpreter")
            if typ == 2:
                if length > 65536 or length % 16:
                    raise ValueError("invalid dynamic section")
                if any(tag == 1 for tag, _ in struct.iter_unpack("<QQ", read(start, length))):
                    raise ValueError("unexpected dynamic dependency")
        if not executable:
            raise ValueError("missing executable segment")


def manifest(worker, source, revision, binary, builder_python):
    validate(worker, source)
    validate(worker, revision)
    check_binary(binary)
    gh = subprocess.check_output(["gh", "--version"], text=True).splitlines()[0].split()[2]
    # The publish job checks its own gh against this value before release.
    tools = dict(build_python=builder_python, attest_python=platform.python_version(), publish_gh=gh)
    if not all(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", v) for v in tools.values()):
        raise ValueError("expected stable runner tool versions")
    return dict(tools=tools, worker=worker, source=source, workflow=revision, target=TARGET,
                recipe=digest(Path(__file__)), sha256=digest(binary))


def build(repo, worker, source, output):
    validate(worker, source)
    git = ["git", "-C", str(repo)]
    check_source(git, source)
    epoch = subprocess.check_output([*git, "show", "-s", "--format=%ct", source], text=True).strip()
    volume = "worker-" + uuid.uuid4().hex
    run = ["docker", "run", "--rm", "--platform", "linux/amd64", "-v", volume + ":/src",
           "-w", "/src", "-e", "SOURCE_DATE_EPOCH=" + epoch, "-e", "WORKER=" + worker]
    subprocess.run(["docker", "volume", "create", volume], check=True)
    try:
        # No repository metadata, host filesystem, socket or CI environment
        # in either build container. Treat source-controlled output as data.
        with tempfile.TemporaryFile() as archive:
            subprocess.run([*git, "archive", source], stdout=archive, check=True)
            archive.seek(0)
            subprocess.run([*run, "-i", "-e", "PNPM=" + PNPM, "-e", "CI=1",
                            "-e", "COREPACK_ENABLE_DOWNLOAD_PROMPT=0", UI_IMAGE, "sh", "-ec", """
                tar -xf -
                test -f "$WORKER/Cargo.lock"
                if [ -d "$WORKER/ui" ] || [ -d "$WORKER/native-ui" ] || [ "$WORKER" = ade ]; then
                    node -e 'const p=require("./package.json");
                      if (p.packageManager.split("+")[0] !== process.env.PNPM.split("+")[0]) process.exit(1);
                      p.packageManager=process.env.PNPM;
                      require("fs").writeFileSync("package.json", JSON.stringify(p))'
                    corepack enable
                    node --version >&2
                    pnpm --version >&2
                    pnpm --filter "./$WORKER/ui..." --filter "./$WORKER/native-ui..." --filter "./$WORKER/web..." install --frozen-lockfile
                    if [ -d "$WORKER/ui" ]; then pnpm --dir "$WORKER/ui" build; fi
                    if [ "$WORKER" = ade ]; then pnpm --dir ade/web build; fi
                    if [ -d "$WORKER/native-ui" ]; then pnpm --dir "$WORKER/native-ui" build; fi
                fi
            """], stdin=archive, check=True)
        with output.open("xb") as result:
            subprocess.run([*run, "-e", "TARGET=" + TARGET, "-e", "TOOLS=" + MUSL_TOOLS,
                            "-e", "SNAPSHOT=" + MUSL_SNAPSHOT, "-e", "RUSTUP_TOOLCHAIN=1.97.1",
                            "-e", "CARGO_BUILD_JOBS=2", "-e", "CARGO_INCREMENTAL=0",
                            "-e", "CARGO_PROFILE_RELEASE_DEBUG=0", "-e", "SKIP_UI_BUILD=1", "-e", "SKIP_WEB_BUILD=1",
                            BUILD_IMAGE, "sh", "-ec", """
                {
                    rm -f /etc/apt/sources.list /etc/apt/sources.list.d/*
                    echo "deb [check-valid-until=no] https://snapshot.debian.org/archive/debian/$SNAPSHOT bookworm main" > /etc/apt/sources.list.d/snapshot.list
                    apt-get update -qq
                    apt-get install -y -qq --allow-downgrades "musl-tools=$TOOLS"
                    rustup target add "$TARGET"
                    rustc -vV
                    cargo -V
                    dpkg-query -W musl-tools
                    cd "$WORKER"
                    CARGO_TARGET_DIR=/target cargo build --release --locked --target "$TARGET" --bin "$WORKER"
                } >&2
                cat "/target/$TARGET/release/$WORKER"
            """], stdout=result, check=True)
        check_binary(output)
    finally:
        subprocess.run(["docker", "volume", "rm", volume], check=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("repo", type=Path)
    parser.add_argument("worker")
    parser.add_argument("source")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    build(args.repo, args.worker, args.source, args.output)
