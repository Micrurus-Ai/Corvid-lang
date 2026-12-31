"""Offline regression test for the production installer. Run with Python 3."""
import io
import hashlib
import os
import platform
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile

INSTALL = Path(__file__).resolve().parent
WINDOWS = os.name == "nt" and "--unix-fixture" not in sys.argv


def main(work):
    root = work / "developer's installation with spaces"
    mocks = work / "commands"
    mocks.mkdir()
    archive = work / ("fixture.zip" if WINDOWS else "fixture.tar.gz")
    env = dict(os.environ, CORVID_HOME=str(root), CORVID_VERSION="v1",
               CORVID_SKIP_EDITOR_EXTENSION="1", CORVID_NO_MODIFY_PROFILE="1",
               FIXTURE=str(archive), PATH=str(mocks) + os.pathsep + os.environ["PATH"])
    for key in ("GITHUB_PATH", "GITHUB_ENV", "OFFLINE", "BUILD_LOG", "FAIL_SWITCH"):
        env.pop(key, None)
    if WINDOWS:
        wrapper = work / "run.ps1"
        wrapper.write_text(r"""$ErrorActionPreference = 'Stop'
# The release's SHA256SUMS.txt lists the archive last served, by the name
# it was asked for, with its real digest or, under BAD_SUM, another.
function Invoke-WebRequest($Uri, $OutFile, [switch]$UseBasicParsing, $ErrorAction) {
    if ($env:OFFLINE) { throw 'offline fixture' }
    if ($Uri.EndsWith('/SHA256SUMS.txt')) {
        $digest = if ($env:BAD_SUM) { '0' * 64 } else { [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($env:FIXTURE))).Replace('-', '').ToLowerInvariant() }
        Set-Content -LiteralPath $OutFile -Value "$digest  $env:SERVED_ASSET" -Encoding ASCII
        return
    }
    $env:SERVED_ASSET = $Uri.Substring($Uri.LastIndexOf('/') + 1)
    Copy-Item -LiteralPath $env:FIXTURE -Destination $OutFile
}
# A file Windows holds for a moment, as a scanner does after a program runs:
# moving or removing LOCK_PATH fails LOCK_TIMES times, or always.
function Test-Held($LiteralPath) {
    if (-not $env:LOCK_PATH -or -not $LiteralPath.EndsWith($env:LOCK_PATH)) { return }
    if ($env:LOCK_TIMES -ne 'always') {
        if ([int]$env:LOCK_TIMES -le 0) { return }
        $env:LOCK_TIMES = [string]([int]$env:LOCK_TIMES - 1)
    }
    throw [IO.IOException]::new("The process cannot access the file '$LiteralPath' because it is being used by another process.")
}
function Move-Item($LiteralPath, $Destination) {
    if ($env:FAIL_SWITCH -and $Destination -eq $env:CORVID_HOME -and
        $LiteralPath.EndsWith('new' + [IO.Path]::DirectorySeparatorChar + 'std')) {
        throw 'simulated package activation failure'
    }
    Test-Held $LiteralPath
    Microsoft.PowerShell.Management\Move-Item -LiteralPath $LiteralPath -Destination $Destination
}
function Remove-Item($LiteralPath, [switch]$Force) {
    Test-Held $LiteralPath
    Microsoft.PowerShell.Management\Remove-Item -LiteralPath $LiteralPath -Force:$Force
}
if (-not $env:TEST_USER_PROFILE) {
    & $env:INSTALLER @args
    return
}
# Redirect this process's HKCU to a temporary key before changing user settings.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TestHive {
    [DllImport("advapi32.dll")]
    public static extern int RegOverridePredefKey(IntPtr key, IntPtr replacement);
}
'@
$testKey = 'Software\CorvidInstallerTest-' + [guid]::NewGuid().ToString('N')
$hive = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($testKey)
$environmentKey = $hive.CreateSubKey('Environment')
$environmentKey.SetValue('Path', 'C:\existing')
$environmentKey.SetValue('CORVID_HOME', 'C:\previous')
$environmentKey.Dispose()
$hkcu = [IntPtr](-2147483647)
try {
    if ([TestHive]::RegOverridePredefKey($hkcu, $hive.Handle.DangerousGetHandle()) -ne 0) {
        throw 'Cannot isolate test registry'
    }
    if ([Environment]::GetEnvironmentVariable('CORVID_HOME', 'User') -ne 'C:\previous') {
        throw 'Registry isolation check failed'
    }
    & $env:INSTALLER
    $installedPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if ($installedPath -ne ((Join-Path $env:CORVID_HOME 'bin') + ';C:\existing')) {
        throw 'Installer did not persist the expected path'
    }
    # Simulate a previous installer that appended its own directory.
    $bin = Join-Path $env:CORVID_HOME 'bin'
    [Environment]::SetEnvironmentVariable('Path', "C:\existing;$bin", 'User')
    & $env:INSTALLER
    if ([Environment]::GetEnvironmentVariable('Path', 'User') -ne $installedPath) {
        throw 'Upgrade did not restore precedence for its managed PATH entry'
    }
    [Environment]::SetEnvironmentVariable('Path', "$installedPath;C:\later", 'User')
    & $env:INSTALLER -Uninstall
    if ([Environment]::GetEnvironmentVariable('Path', 'User') -ne 'C:\existing;C:\later' -or
        [Environment]::GetEnvironmentVariable('CORVID_HOME', 'User') -ne 'C:\previous') {
        throw 'Uninstall failed to restore user environment'
    }
} finally {
    [void][TestHive]::RegOverridePredefKey($hkcu, [IntPtr]::Zero)
    $hive.Dispose()
    [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($testKey)
}
""")
        env["INSTALLER"] = str(INSTALL / "install.ps1")
        command = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(wrapper)]
        (mocks / "git.cmd").write_text('@echo %* > "%CLONE_LOG%"\n@if not defined BUILD_LOG exit /b 3\n@mkdir "%~7"\n@exit /b 0\n')
        (mocks / "cargo.cmd").write_text('@echo failed>"%BUILD_LOG%"\n@exit /b 7\n')
        binary = "bin/corvid.exe"
    else:
        shell = shutil.which("sh") if os.name != "nt" else "C:/Program Files/Git/bin/bash.exe"
        command = [shell, str(INSTALL / "install.sh")]
        binary = "bin/corvid"
        scripts = {
            "mv": '''if [ -n "${FAIL_SWITCH:-}" ]; then
    case "$1" in */.corvid-installing/new/std) exit 1;; esac
fi
exec /bin/mv "$@"''',
            # A request with no `-o` is the installer asking a download's
            # size, which the fixture does not answer. The loop once ran
            # until `-o` and never ended without one under a shell whose
            # `shift` fails quietly, as macOS's `sh` does.
            # The release's SHA256SUMS.txt lists the archive last served,
            # by the name it was asked for, with its real digest or, under
            # BAD_SUM, another.
            "curl": '''test -z "${OFFLINE:-}" || exit 1
while [ "$#" -gt 0 ] && [ "$1" != "-o" ]; do shift; done
[ "$#" -ge 2 ] || exit 0
case "$3" in
  */SHA256SUMS.txt)
    if [ -n "${BAD_SUM:-}" ]; then digest=0000000000000000000000000000000000000000000000000000000000000000
    else digest="$({ sha256sum "$FIXTURE" 2>/dev/null || shasum -a 256 "$FIXTURE"; } | cut -d' ' -f1)"; fi
    printf '%s  %s\n' "$digest" "$(cat "$FIXTURE.served")" > "$2" ;;
  *) printf '%s' "${3##*/}" > "$FIXTURE.served"; cp "$FIXTURE" "$2" ;;
esac''',
            "git": '''echo "$*" > "$CLONE_LOG"
test -n "${BUILD_LOG:-}" || exit 3
mkdir "$7"''',
            "cargo": 'echo failed > "$BUILD_LOG"; exit 7',
        }
        if os.name == "nt":
            setup = work / "environment.sh"
            setup.write_bytes(b'export PATH="$(cygpath -u "$MOCK_COMMANDS"):$PATH"\n')
            env.update(BASH_ENV=setup.as_posix(), MOCK_COMMANDS=str(mocks))
            scripts["uname"] = 'case "$1" in -s) echo Linux;; -m) echo x86_64;; esac'
        for name, body in scripts.items():
            path = mocks / name
            path.write_bytes(("#!/bin/sh\n" + body + "\n").encode())
            path.chmod(0o755)

    def package(version, extension=False):
        if WINDOWS:
            source = work / "cli.rs"
            source.write_text('fn main() { println!("corvid ' + version + '"); }')
            exe = work / "corvid.exe"
            subprocess.run(["rustc", str(source), "-o", str(exe)], check=True, cwd=work)
            with zipfile.ZipFile(archive, "w") as out:
                out.write(exe, binary)
                out.writestr("std/version", version)
        else:
            data = ('#!/bin/sh\necho "corvid ' + version + '"\n').encode()
            with tarfile.open(archive, "w:gz") as out:
                info = tarfile.TarInfo(binary)
                info.mode, info.size = 0o755, len(data)
                out.addfile(info, io.BytesIO(data))
                info = tarfile.TarInfo("std/version")
                info.size = len(version)
                out.addfile(info, io.BytesIO(version.encode()))
                if extension:
                    info = tarfile.TarInfo("extensions/corvid.vsix")
                    info.size = len(b"vsix")
                    out.addfile(info, io.BytesIO(b"vsix"))

    def run(success=True, extra=()):
        attempt = subprocess.run([*command, *extra], env=env, cwd=work, capture_output=True, text=True)
        assert (attempt.returncode == 0) == success, attempt.stdout + attempt.stderr
        assert not (root / ".corvid-installing").exists()
        return attempt.stdout

    def check_version(expected):
        argv = [str(root / binary), "--version"]
        if os.name == "nt" and not WINDOWS:
            argv.insert(0, shell)
        actual = subprocess.check_output(argv, text=True).strip()
        assert actual == "corvid " + expected, actual
        assert (root / "std/version").read_text() == expected
        assert (root / "settings.txt").read_text() == "keep"

    if not WINDOWS:
        profile_dir = work / "profile"
        profile_dir.mkdir()
        profile = profile_dir / ".profile"
        profile.write_bytes(b"# CORVID_HOME notes\n")
        env.update(HOME=profile_dir.as_posix(), CORVID_NO_MODIFY_PROFILE="0")
    root.mkdir()
    (root / "settings.txt").write_text("keep")
    for index, tag in enumerate(("v1", "v2", "v1")):
        env["CORVID_VERSION"] = tag
        package(tag)
        output = run()
        check_version(tag)
        if WINDOWS and index == 0:
            exports = [line.strip() for line in output.splitlines() if line.startswith("  $env:")]
            assert len(exports) == 2, output
            probe = subprocess.check_output(
                ["powershell", "-NoProfile", "-Command", "\n".join([*exports, "corvid --version"])],
                cwd=work, text=True,
            )
            assert probe.strip() == "corvid v1", probe
        # A package-shaped directory the installer did not supply stays unmanaged.
        if index == 0:
            (root / "lib").mkdir()
            (root / "lib/custom").write_text("keep")
        assert (root / "lib/custom").read_text() == "keep"

    package("v2")
    # A failed activation must restore the original files with their Unix metadata.
    # In particular, copying file contents back can sever a developer's hard link.
    if os.name == "posix":
        original = root / "std/version"
        original.chmod(0o640)
        alias = work / "installed-version"
        os.link(original, alias)
        shortcut = root / "std/current"
        shortcut.symlink_to("version")
    env["FAIL_SWITCH"] = "1"
    run(False)
    check_version("v1")
    del env["FAIL_SWITCH"]
    if os.name == "posix":
        assert original.stat().st_mode & 0o7777 == 0o640
        assert original.samefile(alias)
        assert shortcut.readlink() == Path("version")
        assert shortcut.samefile(original)

    if WINDOWS:
        # Windows holds a file it has just run for a moment, so moving the
        # staged corvid.exe after its version check, or removing the one it
        # replaced, can fail once or twice and then work. On main at
        # 65d74b91e the install gave up, and the error from removing the
        # workspace replaced the install's own.
        def flat(text):
            return "".join(text.split())
        env.update(LOCK_PATH="new\\bin", LOCK_TIMES="3")
        run()
        check_version("v2")
        package("v1")
        env.update(LOCK_PATH="previous\\bin\\corvid.exe", LOCK_TIMES="3")
        run()
        check_version("v1")
        # A file held for good: the install's own error is what the person
        # reads, the workspace left behind is named, and the next install
        # says what to delete.
        package("v2")
        env.update(FAIL_SWITCH="1", LOCK_PATH="new\\bin\\corvid.exe", LOCK_TIMES="always")
        attempt = subprocess.run(command, env=env, cwd=work, capture_output=True, text=True)
        said = attempt.stdout + attempt.stderr
        assert attempt.returncode != 0, said
        assert flat("simulated package activation failure") in flat(said), said
        assert flat("Could not remove the installer's workspace") in flat(said), said
        check_version("v1")
        for key in ("FAIL_SWITCH", "LOCK_PATH", "LOCK_TIMES"):
            del env[key]
        attempt = subprocess.run(command, env=env, cwd=work, capture_output=True, text=True)
        said = attempt.stdout + attempt.stderr
        assert attempt.returncode != 0, said
        assert flat("If no install is running, delete that folder and run the installer again.") in flat(said), said
        check_version("v1")
        shutil.rmtree(root / ".corvid-installing")

    if WINDOWS:
        invalid = b"invalid executable"
        with zipfile.ZipFile(archive, "w") as out:
            out.writestr(binary, invalid)
        attempt = subprocess.run(command, env=env, cwd=work, capture_output=True, text=True)
        assert attempt.returncode != 0
        # PowerShell can wrap the diagnostic to the console width.
        assert hashlib.sha256(invalid).hexdigest() in "".join(attempt.stderr.split()).lower(), attempt.stderr
        check_version("v1")

    # A download that does not match the SHA-256 its release publishes
    # stops the install, and nothing is built from source in its place.
    package("v2")
    env.update(BAD_SUM="1", CLONE_LOG=str(work / "bad-sum-clone.log"))
    attempt = subprocess.run(command, env=env, cwd=work, capture_output=True, text=True)
    said = attempt.stdout + attempt.stderr
    assert attempt.returncode != 0, said
    assert "butitsreleasesays" + "0" * 64 in "".join(said.split()), said
    assert not (work / "bad-sum-clone.log").exists(), "a download that did not match was built from source"
    assert not (root / ".corvid-installing").exists()
    check_version("v1")
    del env["BAD_SUM"], env["CLONE_LOG"]

    archive.write_bytes(b"incomplete download")
    run(False)
    check_version("v1")
    env.update(OFFLINE="1", CLONE_LOG=str(work / "clone.log"))
    run(False)
    assert "--branch v1" in (work / "clone.log").read_text()
    check_version("v1")
    env["BUILD_LOG"] = str(work / "build.log")
    run(False)
    assert (work / "build.log").is_file()
    check_version("v1")
    if not WINDOWS:
        assert profile.read_text().count("export CORVID_HOME=") == 1
        with profile.open("ab") as output:
            output.write(b"export MY_SETTING=1\n")
    external = work / "project"
    external.mkdir()
    (external / "source.cor").write_text("# user source")
    link = root / "std/project"
    if WINDOWS:
        subprocess.run(["cmd", "/c", "mklink", "/J", str(link), str(external)], check=True)
    elif os.name != "nt":
        link.symlink_to(external, target_is_directory=True)
    holder = None
    if WINDOWS:
        # A folder is held while a program works in it. Removing it fails
        # inside .NET, which PowerShell reports as an error of its own, and
        # the uninstaller gave up at once.
        holder = subprocess.Popen([sys.executable, "-c", "import time; print('here', flush=True); time.sleep(5)"],
                                  cwd=root / "std", stdout=subprocess.PIPE, text=True)
        assert holder.stdout.readline().strip() == "here"
    run(extra=["-Uninstall" if WINDOWS else "--uninstall"])
    if holder:
        holder.wait()
    assert (external / "source.cor").read_text() == "# user source"
    assert not (root / binary).exists()
    assert not (root / "std").exists()
    assert (root / "lib/custom").read_text() == "keep"
    assert (root / "settings.txt").read_text() == "keep"
    assert not (root / ".corvid-package-files").exists()
    if not WINDOWS:
        assert profile.read_text().splitlines() == ["# CORVID_HOME notes", "export MY_SETTING=1"]
        env.pop("OFFLINE")
        root = work / "developer's manual PATH installation"
        env["CORVID_HOME"] = str(root)
        env["CORVID_NO_MODIFY_PROFILE"] = "1"
        package("v1")
        output = run()
        exports = [line.strip() for line in output.splitlines() if line.startswith("  export ")]
        assert len(exports) == 2, output
        probe = subprocess.check_output([shell, "-c", "\n".join([*exports, "corvid --version"])],
                                        cwd=work, text=True)
        assert probe.strip() == "corvid v1", probe
        run(extra=["--uninstall"])

        # A new account has no shell startup file. The installer creates the
        # one the login shell reads, so a new terminal finds corvid, and the
        # uninstaller takes the lines out again.
        darwin = platform.system() == "Darwin"
        for login_shell, startup in (("/bin/zsh", ".zshrc"),
                                     ("/bin/bash", ".bash_profile" if darwin else ".bashrc"),
                                     ("/bin/sh", ".profile"),
                                     # A container or job runner may set no
                                     # SHELL at all; the install still ends.
                                     (None, ".profile")):
            fresh = work / ("new account " + (login_shell or "no shell").replace("/", " ") + " " + startup)
            fresh.mkdir()
            root = fresh / ".corvid"
            env.update(HOME=str(fresh), CORVID_HOME=str(root), CORVID_NO_MODIFY_PROFILE="0")
            if login_shell is None:
                env.pop("SHELL", None)
            else:
                env["SHELL"] = login_shell
            package("v1")
            output = run()
            assert "warning" not in output.lower(), output
            if login_shell is None:
                # bash fills an unset SHELL from the account's login shell
                # (macOS runners: /bin/bash, so .bash_profile); dash leaves
                # it empty, so .profile. Either way one startup file is made.
                made = [p.name for p in fresh.iterdir() if p.name != ".corvid"]
                assert len(made) == 1 and made[0] in (".profile", ".bashrc", ".bash_profile", ".zshrc"), made
                startup = made[0]
            created = fresh / startup
            assert sorted(p.name for p in fresh.iterdir() if p.name != ".corvid") == [startup], list(fresh.iterdir())
            probe = subprocess.check_output([shell, "-c", '. "$HOME/' + startup + '"; corvid --version'],
                                            env=env, cwd=work, text=True)
            assert probe.strip() == "corvid v1", probe
            run(extra=["--uninstall"])
            assert "corvid" not in created.read_text(), created.read_text()

        # Under WSL the `code` on PATH is often the Windows editor, which
        # cannot read a file in the Linux home: it printed
        # ERR_UNC_HOST_NOT_ALLOWED over the installer's lines and "failed".
        # The installer skips it and says so, and does not run it.
        if not darwin:
            fresh = work / "new account under WSL"
            windows_bin = work / "windows drives/c/Program Files/Microsoft VS Code/bin"
            windows_bin.mkdir(parents=True)
            log = work / "windows-code.log"
            (windows_bin / "code").write_bytes(b'#!/bin/sh\necho "$*" > "$CODE_LOG"\necho ERR_UNC_HOST_NOT_ALLOWED >&2\nexit 1\n')
            (windows_bin / "code").chmod(0o755)
            fresh.mkdir()
            root = fresh / ".corvid"
            before = dict(env)
            env.update(HOME=str(fresh), CORVID_HOME=str(root), CODE_LOG=str(log), CORVID_SKIP_EDITOR_EXTENSION="0",
                       CORVID_NO_MODIFY_PROFILE="1", WSL_DISTRO_NAME="Ubuntu", CORVID_WSL_DRIVES=str(work / "windows drives"),
                       PATH=str(mocks) + ":" + str(windows_bin) + ":/usr/bin:/bin:/usr/sbin:/sbin")
            package("v1", extension=True)
            output = run()
            assert "Skipping syntax highlighting for code: it is the Windows editor" in output, output
            assert "ERR_UNC_HOST_NOT_ALLOWED" not in output and "installation failed" not in output, output
            assert not log.exists(), "the Windows editor was run: " + log.read_text()
            # The same editor, with the extension on a Windows drive too, is used.
            root = work / "windows drives/c/Users/dev/.corvid"
            env["CORVID_HOME"] = str(root)
            package("v1", extension=True)
            output = run()
            assert "Skipping syntax highlighting" not in output, output
            # It fails here (the stand-in always does); what it printed is shown under the warning, not over a progress line.
            assert "code extension installation failed" in output and "    ERR_UNC_HOST_NOT_ALLOWED" in output, output
            assert log.read_text().strip().startswith("--install-extension "), log.read_text()
            env.clear()
            env.update(before)

        # On macOS, VS Code's command lives inside its app until the person
        # puts it on PATH; the installer finds it there.
        if darwin:
            fresh = work / "new account with VS Code"
            app_bin = fresh / "Applications/Visual Studio Code.app/Contents/Resources/app/bin"
            app_bin.mkdir(parents=True)
            log = work / "code.log"
            (app_bin / "code").write_bytes(b'#!/bin/sh\necho "$*" > "$CODE_LOG"\n')
            (app_bin / "code").chmod(0o755)
            root = fresh / ".corvid"
            # Only the system's commands and the mocks, so no editor this
            # machine has installed is found or touched.
            env.update(HOME=str(fresh), SHELL="/bin/zsh", CORVID_HOME=str(root), CODE_LOG=str(log),
                       CORVID_SKIP_EDITOR_EXTENSION="0", PATH=str(mocks) + ":/usr/bin:/bin:/usr/sbin:/sbin")
            package("v1", extension=True)
            output = run()
            assert "code will highlight .cor files" in output, output
            assert log.read_text().strip() == "--install-extension " + str(root.resolve() / "extensions/corvid.vsix") + " --force", log.read_text()
            env["CORVID_SKIP_EDITOR_EXTENSION"] = "1"
            run(extra=["--uninstall"])
    else:
        package("v1")
        env.pop("OFFLINE")
        env.update(TEST_USER_PROFILE="1", CORVID_NO_MODIFY_PROFILE="0",
                   CORVID_HOME=str(work / "profile install"))
        run()
        assert not Path(env["CORVID_HOME"]).exists()
    print("Install, upgrade, rollback, failed replacement and uninstall passed.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
