"""Run the reading-list routes and extraction transactions on disposable PostgreSQL."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import urlencode

from verify_live_subscriptions import postgres_environment
from verify_reading_list import read, serve


EXAMPLE = Path(__file__).resolve().parents[1] / "examples/reading_list"
PROBE = """
import "./extraction_storage" use create_job, latest_job, reserve_extraction, finish_extraction

traces: none

fn message(result: Result<String, String>) -> String:
    return match result:
        Ok(text) -> text
        Err(reason) -> reason

server extraction_trial:
    route POST "/start" -> json String:
        return message(create_job("test reader", "Extract a title", 2, 5))

    route POST "/extract" -> json String:
        return match reserve_extraction():
            Ok(Some(lease)) -> message(finish_extraction(lease, "Persuasion"))
            _ -> "No reservation"

    route GET "/progress" -> json Int:
        jobs = latest_job("test reader")
        return jobs[0].spent
"""


def verify(cli, root, env):
    project = root / "reading-list"
    shutil.copytree(EXAMPLE, project)
    source = project / "src/main.cor"
    sqlite = 'engine: sqlite\n    location: "reading.sqlite"'
    postgres = ('engine: postgres\n    location: env("CORVID_TEST_POSTGRES_URL")\n'
                '    tls: disabled\n    connections: 4')
    original = source.read_text(encoding="utf-8")
    assert original.count(sqlite) == 1
    source.write_text(original.replace(sqlite, postgres), encoding="utf-8")
    options = ["--dir", "postgres/migrations", "--program", "src/main.cor",
               "--state", "postgres-history.json"]
    for command in ("up", "up", "status"):
        result = subprocess.run([cli, "migrate", command, "--details", *options], cwd=project, env=env,
                                text=True, stdout=subprocess.PIPE, check=True)
    assert "pending_count: 0" in result.stdout and "drift_count: 0" in result.stdout, result.stdout
    with serve(cli, project, env) as url:
        body = urlencode({"shelf": 2, "title": "A revised title"}).encode()
        assert "Shelf 2: A revised title" in read(url + "/save", body)
        assert "Shelf 2: A revised title" in read(url)
    probe = project / "src/extraction_trial.cor"
    probe.write_text(PROBE, encoding="utf-8")
    with serve(cli, project, env, source="src/extraction_trial.cor") as url:
        with ThreadPoolExecutor(max_workers=6) as pool:
            starts = list(pool.map(lambda _: json.loads(read(url + "/start", b"")), range(6)))
        assert starts.count("Started") == 1, starts
        assert json.loads(read(url + "/extract", b"")) == "Completed"
        assert json.loads(read(url + "/progress")) == 1
    print("PostgreSQL migrations, shelf edit, worker reservation, typed receipt and budget passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    args = parser.parse_args()
    with TemporaryDirectory() as path:
        root = Path(path)
        with postgres_environment(root) as env:
            verify(args.cli.resolve(), root, env)
