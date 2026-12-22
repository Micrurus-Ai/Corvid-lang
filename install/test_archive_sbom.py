"""A release's inventory names every Rust crate it links, and how they
depend on each other.

`rust_notices.py` walks Cargo's resolved graph once and writes both the
notices and the graph; `archive_sbom.py` reads the graph into the
CycloneDX inventory and refuses one that is incomplete. Run with Python
3.11 or later.
"""

import io
import json
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import archive_sbom  # noqa: E402
import rust_notices  # noqa: E402

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index#"


def package(name, version, source="registry"):
    if source == "registry":
        return {"id": f"{REGISTRY}{name}@{version}", "name": name, "version": version,
                "source": "registry+https://github.com/rust-lang/crates.io-index"}
    return {"id": f"path+file:///home/builder/corvid/crates/{name}#{version}", "name": name,
            "version": version, "source": None}


def edge(target, kind=None):
    return {"pkg": target["id"], "dep_kinds": [{"kind": kind, "target": None}]}


def metadata():
    """Three products and one shared Corvid crate; `serde` is reached
    through it, `itoa` through `serde`, `cc` as a build dependency, and
    `proptest` only as a dev dependency, so it is not linked."""
    cli, lsp, runtime = (package(n, "0.3.0", None) for n in ("corvid-cli", "corvid-lsp", "corvid-native-runtime"))
    shared = package("corvid-runtime", "0.3.0", None)
    serde, itoa, cc, proptest = package("serde", "1.0.1"), package("itoa", "1.0.2"), package("cc", "1.2.0"), package("proptest", "1.4.0")
    nodes = {
        cli["id"]: [edge(shared), edge(proptest, "dev")],
        lsp["id"]: [edge(shared)],
        runtime["id"]: [edge(shared), edge(cc, "build")],
        shared["id"]: [edge(serde)],
        serde["id"]: [edge(itoa)],
        itoa["id"]: [], cc["id"]: [], proptest["id"]: [],
    }
    return {
        "packages": [cli, lsp, runtime, shared, serde, itoa, cc, proptest],
        "workspace_members": [cli["id"], lsp["id"], runtime["id"], shared["id"]],
        "resolve": {"nodes": [{"id": i, "deps": deps} for i, deps in nodes.items()]},
    }


def notices(crates):
    return "".join(f"\n=== {name} {version} ===\nDeclared license: MIT\n" for name, version in crates)


def archive(work, graph, notice_text):
    """A release archive holding what the inventory reads."""
    path = work / "corvid-x86_64-unknown-linux-gnu.tar.gz"
    vsix = io.BytesIO()
    with zipfile.ZipFile(vsix, "w") as out:
        out.writestr("extension/package.json", json.dumps({"name": "corvid", "version": "0.3.0"}))
    entries = {
        "lib/corvid-rust-notices.txt": notice_text.encode(),
        "lib/corvid-rust-dependencies.json": json.dumps(graph).encode(),
        "runtime-py/pyproject.toml": b'[project]\nname = "corvid-runtime"\nversion = "0.3.0"\n',
        "extensions/corvid.vsix": vsix.getvalue(),
        "bin/corvid": b"binary",
    }
    with tarfile.open(path, "w:gz") as out:
        for name, data in entries.items():
            info = tarfile.TarInfo("corvid-x86_64-unknown-linux-gnu/" + name)
            info.size = len(data)
            out.addfile(info, io.BytesIO(data))
    return path


class RustDependencyInventory(unittest.TestCase):
    def setUp(self):
        self.work = Path(tempfile.mkdtemp())
        self.graph = rust_notices.graph(metadata(), "x86_64-unknown-linux-gnu")
        self.linked = [("cc", "1.2.0"), ("itoa", "1.0.2"), ("serde", "1.0.1")]

    def test_the_notices_and_the_graph_come_from_one_walk(self):
        names = sorted((p["name"], p["version"]) for p in rust_notices.dependencies(metadata()))
        third_party = sorted((c["name"], c["version"]) for c in self.graph["crates"] if not c["corvid"])
        self.assertEqual(names, self.linked)
        self.assertEqual(third_party, self.linked)

    def test_a_dev_dependency_is_not_linked_and_no_build_path_is_written(self):
        written = json.dumps(self.graph)
        self.assertNotIn("proptest", written)
        self.assertNotIn("/home/builder", written)
        self.assertEqual(self.graph["products"], ["path:corvid-cli@0.3.0", "path:corvid-lsp@0.3.0",
                                                  "path:corvid-native-runtime@0.3.0"])

    def test_the_inventory_has_every_edge_of_the_graph(self):
        bom = archive_sbom.inventory(archive(self.work, self.graph, notices(self.linked)))
        depends = {d["ref"]: d["dependsOn"] for d in bom["dependencies"]}
        root = bom["metadata"]["component"]["bom-ref"]
        self.assertEqual(depends[root], self.graph["products"])
        self.assertEqual(depends["path:corvid-runtime@0.3.0"], [REGISTRY + "serde@1.0.1"])
        self.assertEqual(depends[REGISTRY + "serde@1.0.1"], [REGISTRY + "itoa@1.0.2"])
        self.assertIn(REGISTRY + "cc@1.2.0", depends["path:corvid-native-runtime@0.3.0"])
        refs = {c["bom-ref"] for c in bom["components"] if "bom-ref" in c}
        for listed in depends.values():
            self.assertTrue(set(listed) <= refs, listed)
        serde = next(c for c in bom["components"] if c.get("name") == "serde")
        self.assertEqual(serde["purl"], "pkg:cargo/serde@1.0.1")
        corvid = next(c for c in bom["components"] if c.get("name") == "corvid-runtime" and c.get("bom-ref"))
        self.assertNotIn("purl", corvid)

    def test_an_edge_to_a_crate_the_graph_does_not_list_is_refused(self):
        self.graph["crates"] = [c for c in self.graph["crates"] if c["name"] != "itoa"]
        with self.assertRaisesRegex(ValueError, r"serde 1\.0\.1 depends on .*itoa@1\.0\.2, which the dependency graph does not list"):
            archive_sbom.inventory(archive(self.work, self.graph, notices(self.linked)))

    def test_notices_and_a_graph_that_list_different_crates_are_refused(self):
        with self.assertRaisesRegex(ValueError, r"only in the notices \[\('ryu', '1\.0\.0'\)\]"):
            archive_sbom.inventory(archive(self.work, self.graph, notices(self.linked + [("ryu", "1.0.0")])))

    def test_a_crate_no_product_reaches_is_refused(self):
        self.graph["crates"].append({"id": REGISTRY + "ryu@1.0.0", "name": "ryu", "version": "1.0.0",
                                     "corvid": False, "dependencies": []})
        with self.assertRaisesRegex(ValueError, "no product reaches: ryu"):
            archive_sbom.inventory(archive(self.work, self.graph, notices(self.linked + [("ryu", "1.0.0")])))

    def test_an_archive_without_the_graph_is_refused(self):
        path = self.work / "corvid-x86_64-unknown-linux-gnu.tar.gz"
        with tarfile.open(path, "w:gz") as out:
            data = notices(self.linked).encode()
            info = tarfile.TarInfo("corvid-x86_64-unknown-linux-gnu/lib/corvid-rust-notices.txt")
            info.size = len(data)
            out.addfile(info, io.BytesIO(data))
        with self.assertRaisesRegex(ValueError, "missing component metadata"):
            archive_sbom.inventory(path)


if __name__ == "__main__":
    unittest.main()
