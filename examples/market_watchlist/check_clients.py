"""Write the Python and TypeScript clients again, then check every language.

    python check_clients.py

Run it after changing `src/main.cor`, and in your build. Each caller that still
uses the old shape of an action is reported at its own line. It needs `corvid`,
mypy, pyright and tsc:

    python -m pip install mypy pyright
    npm install --global typescript
"""
import json
import os
import pathlib
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
CLIENTS = HERE / "clients"
# The TypeScript package every generated client imports.
CORVID_CLIENT = pathlib.Path(
    os.environ.get("CORVID_CLIENT") or HERE.parent.parent / "sdk" / "typescript" / "client" / "src" / "index.ts"
)


def tool(name: str) -> str:
    found = os.environ.get(name.upper()) or shutil.which(name)
    if not found:
        sys.exit(f"`{name}` was not found. Install it, or set {name.upper()} to where it is. Nothing was checked.")
    return found


def passes(title: str, command: list[str]) -> bool:
    print(f"== {title}", flush=True)
    return subprocess.run(command, cwd=HERE).returncode == 0


def main() -> int:
    corvid, tsc = tool("corvid"), tool("tsc")
    python = [sys.executable, "-m"]
    for checker in ("mypy", "pyright"):
        if subprocess.run([*python, checker, "--version"], capture_output=True).returncode != 0:
            sys.exit(f"`{checker}` was not found. Run `python -m pip install {checker}`. Nothing was checked.")

    # The clients are written only from a program that is correct, so a
    # mistake in it is fixed first.
    if not passes("Corvid", [corvid, "check", "src/main.cor"]):
        return 1
    if not passes("Writing the Python client", [corvid, "generate", "sdk", "src/main.cor", "--language", "python", "--out", "clients"]):
        return 1
    if not passes("Writing the TypeScript client", [corvid, "contract", "ts-client", "src/main.cor", "--out", "clients/generated"]):
        return 1

    settings = {
        "compilerOptions": {
            "strict": True, "noEmit": True, "target": "es2022", "module": "esnext", "moduleResolution": "bundler",
            "allowImportingTsExtensions": True, "lib": ["es2023", "dom", "dom.iterable"], "types": [], "skipLibCheck": True,
            "paths": {"@corvid-lang/client": [CORVID_CLIENT.as_posix()]},
        },
        "files": ["../watch.ts"],
    }
    (CLIENTS / "generated" / "tsconfig.json").write_text(json.dumps(settings, indent=2), encoding="utf-8")
    checks = [
        passes("Python, with mypy", [*python, "mypy", "--strict", "clients/watch.py"]),
        passes("Python, with pyright", [*python, "pyright", "clients/watch.py", "clients/models.py"]),
        passes("TypeScript, with tsc", [tsc, "--project", "clients/generated/tsconfig.json"]),
    ]
    print("Every caller matches the app." if all(checks) else "A caller does not match the app: see the lines above.")
    return 0 if all(checks) else 1


if __name__ == "__main__":
    sys.exit(main())
