"""Collect packaged licence notices from the locked Windows dependency graph."""
import json
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
destination = Path(sys.argv[1]).resolve()
destination.mkdir(parents=True, exist_ok=True)
metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--format-version', '1', '--locked', '--offline', '--filter-platform', 'x86_64-pc-windows-msvc'], cwd=root, text=True))
lines = ['# Dependency notices', '', '| Package | Licence | Packaged notices |', '| --- | --- | --- |']
for package in sorted(metadata['packages'], key=lambda item: (item['name'], item['version'])):
    if package['source'] is None:
        continue
    source = Path(package['manifest_path']).parent
    notices = [path for path in source.rglob('*') if path.is_file() and any(word in path.name.upper() for word in ['LICENSE', 'LICENCE', 'COPYING', 'COPYRIGHT', 'NOTICE', 'OFL'])]
    target = destination / (package['name'] + '-' + package['version'])
    for path in notices:
        output = target / path.relative_to(source)
        output.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, output)
    names = ', '.join(str(path.relative_to(source)).replace('\\', '/') for path in notices) or 'See upstream package metadata'
    repository = package.get('repository') or ('https://crates.io/crates/' + package['name'])
    lines.append(f"| [{package['name']} {package['version']}]({repository}) | {package.get('license') or 'See upstream'} | {names} |")
(destination / 'README.md').write_text('\n'.join(lines)+'\n', encoding='utf-8')
print('Dependency notice index created')
