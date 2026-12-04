"""Fail before building if a release tag disagrees with any package version."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def validate(tag):
    if not re.fullmatch(r'v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?', tag):
        raise ValueError('Expected a version tag such as v0.1.0')
    version = tag[1:]
    versions = [json.loads((ROOT / p).read_text())['version'] for p in ('package.json','package-lock.json','src-tauri/tauri.conf.json')]
    versions.append(re.search(r'^version = "([^"]+)"', (ROOT / 'Cargo.toml').read_text(), re.M)[1])
    if any(value != version for value in versions):
        raise ValueError(f'Tag {tag} does not match all package versions: {versions}')
    return version

if __name__ == '__main__':
    print(validate(sys.argv[1]))
