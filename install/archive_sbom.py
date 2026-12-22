"""Write a CycloneDX inventory of a packaged Corvid distribution (Python 3.11+)."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import tarfile
import tomllib
import zipfile
from urllib.parse import quote

from rust_notices import GRAPH, PRODUCTS


def members(path):
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if not entry.is_dir():
                    with archive.open(entry) as content:
                        yield entry.filename, content
    else:
        with tarfile.open(path, "r|gz") as archive:
            for entry in archive:
                if entry.isfile():
                    with archive.extractfile(entry) as content:
                        yield entry.name, content
                elif not entry.isdir():
                    raise ValueError(f"Unexpected archive entry: {entry.name}")


def component(name, version, ecosystem):
    result = {"type": "library", "name": name, "version": version, "group": ecosystem}
    if ecosystem in ("cargo", "npm", "pypi"):
        result["purl"] = f"pkg:{ecosystem}/{quote(name)}@{quote(version, safe='')}"
    return result


def editor_components(data):
    result = []
    with zipfile.ZipFile(io.BytesIO(data)) as vsix:
        for name in vsix.namelist():
            extension = name == "extension/package.json"
            if extension or re.search(r"/node_modules/(?:@[^/]+/)?[^/]+/package\.json$", name):
                package = json.loads(vsix.read(name))
                result.append(component(package["name"], package["version"],
                                        "vscode" if extension else "npm"))
    if not any(c["group"] == "vscode" for c in result):
        raise ValueError("Missing editor extension manifest")
    return result


def rust_components(graph, notices):
    """The Rust crates a distribution links, as components, and how they
    depend on each other, from the graph `rust_notices.py` wrote beside the
    notices. Refuses a graph that names a crate it does not list, leaves
    one unreached, or lists other crates than the notices do."""
    crates = {crate["id"]: crate for crate in graph["crates"]}
    if len(crates) != len(graph["crates"]):
        raise ValueError("A Rust crate is listed twice in the dependency graph")
    products = graph["products"]
    if sorted(crates[p]["name"] for p in products if p in crates) != sorted(PRODUCTS):
        raise ValueError(f"The dependency graph's products are not {', '.join(sorted(PRODUCTS))}")
    for crate in crates.values():
        for dependency in crate["dependencies"]:
            if dependency not in crates:
                raise ValueError(f"{crate['name']} {crate['version']} depends on {dependency}, "
                                 "which the dependency graph does not list")
    reached, pending = set(), list(products)
    while pending:
        current = pending.pop()
        if current not in reached:
            reached.add(current)
            pending.extend(crates[current]["dependencies"])
    if set(crates) - reached:
        unreached = sorted(crates[i]["name"] for i in set(crates) - reached)
        raise ValueError(f"The dependency graph lists crates no product reaches: {', '.join(unreached)}")
    third_party = sorted((c["name"], c["version"]) for c in crates.values() if not c["corvid"])
    if third_party != sorted(notices):
        missing = sorted(set(notices) - set(third_party))
        extra = sorted(set(third_party) - set(notices))
        raise ValueError("The Rust notices and the dependency graph list different crates: "
                         f"only in the notices {missing}, only in the graph {extra}")
    components = []
    for crate in sorted(crates.values(), key=lambda c: c["id"]):
        result = component(crate["name"], crate["version"], "corvid" if crate["corvid"] else "cargo")
        result["bom-ref"] = crate["id"]
        components.append(result)
    dependencies = [{"ref": crate["id"], "dependsOn": crate["dependencies"]}
                    for crate in sorted(crates.values(), key=lambda c: c["id"])]
    return components, products, dependencies


def hashes(digest):
    return [{"alg": "SHA-256", "content": digest}]


def inventory(path):
    root = path.name.removesuffix(".tar.gz").removesuffix(".zip")
    notices = "lib/corvid-rust-notices.txt"
    graph = "lib/" + GRAPH
    runtime = "runtime-py/pyproject.toml"
    editor = "extensions/corvid.vsix"
    files = {}
    packages = []
    rows, links = None, None
    for name, content in members(path):
        prefix, slash, relative = name.partition("/")
        if prefix != root or not slash or relative in files:
            raise ValueError(f"Unexpected or duplicate archive member: {name}")
        if relative in (notices, graph, runtime, editor):
            data = content.read()
            digest = hashlib.sha256(data).hexdigest()
            if relative == notices:
                rows = [(n.decode(), v.decode()) for n, v in
                        re.findall(rb"^=== ([\w-]+) (\S+) ===\r?\nDeclared license:", data, re.M)]
                if not rows:
                    raise ValueError("Empty Rust dependency inventory")
            elif relative == graph:
                links = json.loads(data)
            elif relative == runtime:
                project = tomllib.loads(data.decode())["project"]
                packages.append(component(project["name"], project["version"], "pypi"))
            else:
                packages.extend(editor_components(data))
        else:
            digest = hashlib.file_digest(content, "sha256").hexdigest()
        files[relative] = {"type": "file", "name": relative, "hashes": hashes(digest)}
    if not {notices, graph, runtime, editor}.issubset(files):
        raise ValueError("Archive is missing component metadata")
    crates, products, dependencies = rust_components(links, rows)
    unique = {(c["group"], c["name"], c["version"]): c for c in packages}
    with path.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()
    return {"bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
            "metadata": {"component": {"type": "application", "name": root, "bom-ref": root,
                                       "hashes": hashes(digest)}},
            "components": crates + [unique[k] for k in sorted(unique)] + [files[k] for k in sorted(files)],
            "dependencies": [{"ref": root, "dependsOn": products}] + dependencies}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.write_bytes((json.dumps(inventory(args.archive), indent=2) + "\n").encode())
