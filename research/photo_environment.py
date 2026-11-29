"""Install dependencies into the dedicated photo mod virtual environment."""
from pathlib import Path
import subprocess
import sys
import sysconfig
from tempfile import NamedTemporaryFile


PYTHON_VERSION = (3, 13)
PYTHON_SERIES = ".".join(map(str, PYTHON_VERSION))
PYTHON_REQUIREMENT = f"Windows x64 CPython {PYTHON_SERIES} (standard build)"


def supported_python():
    return (sys.implementation.name == "cpython"
            and sys.version_info[:2] == PYTHON_VERSION
            and sysconfig.get_platform() == "win-amd64"
            and not sysconfig.get_config_var("Py_GIL_DISABLED"))


def headless_pymhf(environment):
    # The pinned PyPI build instantiates interactive CLI prompts on import.
    # The mod loader uses its library entry point with explicit settings.
    path = environment / "Lib/site-packages/pymhf/__init__.py"
    content = path.read_bytes()
    old = b'if not SPHINX_AUTODOC_RUNNING and os.environ.get("PYTEST_VERSION") is None:'
    new = b'if __name__ == "__main__" and ' + old[3:]
    if content.count(new) == 1:
        return
    if content.count(old) != 1:
        raise ValueError("The pinned pyMHF CLI prompt guard was not found.")
    with NamedTemporaryFile(dir=path.parent, delete=False) as staged:
        staged.write(content.replace(old, new))
        temporary = Path(staged.name)
    try:
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)


def ensure_environment(root):
    environment = root / f".venv-{PYTHON_SERIES}"
    python = environment / "Scripts/python.exe"
    if not python.is_file():
        import venv

        print("Creating the photo mod's Python environment", flush=True)
        venv.EnvBuilder(with_pip=True).create(environment)
    print("Checking the pinned dependencies", flush=True)
    subprocess.run([python, "-m", "pip", "--disable-pip-version-check", "install",
                    "-r", root / "requirements.txt"], check=True)
    headless_pymhf(environment)
    return python
