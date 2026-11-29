"""Install dependencies into the dedicated photo mod virtual environment."""
from pathlib import Path
import subprocess
from tempfile import NamedTemporaryFile
import venv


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
    environment = root / ".venv"
    python = environment / "Scripts/python.exe"
    if not python.is_file():
        print("Creating the photo mod's Python environment", flush=True)
        venv.EnvBuilder(with_pip=True).create(environment)
    print("Checking the pinned dependencies", flush=True)
    subprocess.run([python, "-m", "pip", "--disable-pip-version-check", "install",
                    "-r", root / "requirements.txt"], check=True)
    headless_pymhf(environment)
    return python
