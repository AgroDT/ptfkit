# ruff: noqa: INP001, S603, S607, T201
"""Run standard generated QRF tests with authenticated external model files."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from ptfkit.models import euptf2_models


ROOT = Path(__file__).resolve().parents[2]


def run(models: Path) -> None:
    models = models.resolve(strict=True)
    names = euptf2_models()
    if not names:
        message = 'no QRF models registered for verification'
        raise RuntimeError(message)
    for name in names:
        path = models / f'{name}.ptfq'
        if not path.is_file():
            raise FileNotFoundError(path)
    environment = {**os.environ, 'PTFKIT_QRF_MODELS': str(models)}
    native_sources = list((ROOT / 'targets/ptfkit-native/tests/c').glob('qrf_*.c'))
    expected_native = {
        f'{language}_{source.stem}'
        for source in native_sources
        for language in ('c', 'cpp_fallback', 'cpp')
    }
    if not expected_native:
        message = 'no generated native QRF tests'
        raise RuntimeError(message)
    rust = [
        'cargo',
        'test',
        '--manifest-path',
        str(ROOT / 'targets/ptfkit-rs/Cargo.toml'),
        '--lib',
        'qrf_verification',
        '--',
    ]
    listing = subprocess.check_output([*rust, '--ignored', '--list'], env=environment, text=True)
    if sum(line.endswith(': test') for line in listing.splitlines()) < len(names):
        message = 'missing generated Rust QRF tests'
        raise RuntimeError(message)
    subprocess.run([*rust, '--ignored', '--test-threads=1'], env=environment, check=True)
    with tempfile.TemporaryDirectory(prefix='ptfkit-qrf-tests-') as temporary:
        report = Path(temporary)
        subprocess.run(
            [
                sys.executable,
                '-m',
                'pytest',
                str(ROOT / 'targets/ptfkit-py/tests'),
                '-m',
                'qrf',
                '--no-cov',
                f'--junitxml={report / "python.xml"}',
            ],
            env=environment,
            check=True,
        )
        subprocess.run(
            [
                'ctest',
                '--test-dir',
                str(ROOT / 'targets/ptfkit-native/build'),
                '-L',
                'qrf',
                '--output-on-failure',
                '--output-junit',
                str(report / 'native.xml'),
            ],
            env=environment,
            check=True,
        )
        for language, minimum in [('python', len(names) * 3), ('native', len(expected_native))]:
            cases = list(ET.parse(report / f'{language}.xml').iter('testcase'))  # noqa: S314
            if len(cases) < minimum or any(case.find('skipped') is not None for case in cases):
                message = f'{language}: missing or skipped generated QRF tests'
                raise RuntimeError(message)
            if language == 'native' and not expected_native.issubset(
                {case.attrib['name'] for case in cases}
            ):
                message = 'missing C11, C++ fallback or C++ module QRF verification'
                raise RuntimeError(message)
    print(f'Generated QRF verification passed for {len(names)} models in all four targets.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--models', required=True, type=Path)
    run(parser.parse_args().models)
