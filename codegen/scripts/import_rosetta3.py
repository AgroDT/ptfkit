# ruff: noqa: INP001, PLC0415
"""Import Rosetta weights and biases from a trusted upstream checkout (pickled NPZ)."""

from __future__ import annotations

import argparse
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
NAMES = ('rose3_mod2_0', 'rose3_mod3_0', 'rose3_mod4_0', 'rose3_mod5_0', 'rose1_unsat_k')


def convert(checkout: Path, output: Path) -> None:
    import numpy as np

    parameters = []
    for name in NAMES:
        with np.load(checkout / f'src/rosetta/data/{name}.npz', allow_pickle=True) as archive:
            weights, biases = archive['weights'], archive['biases']
            for member in range(int(archive['nboot'])):
                for layer in range(int(archive['nlayer'])):
                    parameters.append(np.ravel(weights[member][layer]))
                    parameters.append(np.ravel(biases[member][layer]))
    np.save(output, np.concatenate(parameters, dtype='<f8'), allow_pickle=False)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--upstream', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=ROOT / 'specs/models/rosetta3/rosetta3.npy')
    args = parser.parse_args()
    convert(args.upstream.resolve(), args.output.resolve())
