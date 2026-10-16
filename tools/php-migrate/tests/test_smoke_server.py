import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from smoke_server import python_executable


class PythonExecutableTests(unittest.TestCase):
    def test_command_name_is_found_on_path_and_can_be_executed(self):
        interpreter = Path(sys.executable)
        with patch.dict(os.environ, {"PATH": str(interpreter.parent)}):
            executable = python_executable(interpreter.name)
            output = subprocess.check_output(
                [str(executable), "-c", "print('converter ready')"], text=True
            )
        self.assertEqual(output.strip(), "converter ready")

    def test_absolute_interpreter_path_is_accepted(self):
        self.assertEqual(python_executable(sys.executable), Path(sys.executable).absolute())

    def test_relative_path_with_spaces_is_accepted(self):
        with tempfile.TemporaryDirectory(prefix="converter python ", dir=Path.cwd()) as folder:
            interpreter = Path(folder) / Path(sys.executable).name
            shutil.copy2(sys.executable, interpreter)
            relative = os.path.join(".", str(interpreter.relative_to(Path.cwd())))
            self.assertEqual(python_executable(relative), interpreter.absolute())

    @unittest.skipIf(os.name == "nt", "virtualenv symlinks require privileges on Windows")
    def test_virtualenv_symlink_is_preserved(self):
        with tempfile.TemporaryDirectory() as folder:
            interpreter = Path(folder) / "python"
            interpreter.symlink_to(sys.executable)
            self.assertEqual(python_executable(str(interpreter)), interpreter)

    def test_missing_command_reports_argument_error(self):
        with patch.dict(os.environ, {"PATH": ""}):
            with self.assertRaises(argparse.ArgumentTypeError):
                python_executable("aetheris-python-does-not-exist")


if __name__ == "__main__":
    unittest.main()
