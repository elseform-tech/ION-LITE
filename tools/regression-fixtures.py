"""Generate read-only CLI cases. Usage: python3 -I -B tools/regression-fixtures.py Payload|Guide|Operations NEW_DIR INPUTS"""
import csv
import json
import sys
from hashlib import sha256
from pathlib import Path


def payload(src, root):
    rows = json.loads((src / 'inventory.json').read_text())
    base = next(r['asarBytes'] for r in rows if r['version'] == 'previous')
    for name, expected in [('valid', 0), ('empty', 1), ('nested', 1), ('8192', 0), ('8193', 1)]:
        builds = []
        for row in rows:
            build = row.copy()
            if name == 'empty':
                build['files'] = []
            elif row['version'] == 'candidate':
                if name == 'nested':
                    item = next(f for f in row['files'] if f['path'] == 'node_modules/@tabler/icons/LICENSE')
                    build['files'] = row['files'] + [dict(item, path='packages/browser/' + item['path'])]
                    build['asarBytes'] += item['bytes'] + 128
                    if build['asarBytes'] - base > 8192:
                        raise ValueError('Nested dependency fixture must remain within budget')
                elif name.isdigit():
                    build['asarBytes'] = base + int(name)
            builds.append(build)
        path = root / (name + '.json')
        path.write_text(json.dumps(builds))
        yield name, [path], expected


def guide(src, root):
    packages = root / 'packages'
    packages.mkdir()
    rows, uppercase = [], []
    for label, name in [('macOS · Apple silicon', 'Ion-darwin-arm64.zip'),
                        ('macOS · Intel', 'Ion-darwin-x64.zip'),
                        ('Linux · arm64', 'Ion-linux-arm64.tar.gz'),
                        ('Linux · x64', 'Ion-linux-x64.tar.gz')]:
        data = name.encode()
        (packages / name).write_bytes(data)
        digest = sha256(data).hexdigest()
        rows.append(f'<article><h3>{label} <small>{len(data)} bytes</small></h3>'
                    f'<code>{name}</code><code>{digest}</code></article>')
        uppercase.append(rows[-1].replace(digest, digest.upper()))

    def main(body):
        return '<main>' + body + '</main>'

    body = ''.join(rows)
    for name, html, expected in [
        ('valid', main(body), 0),
        ('reordered-uppercase', main(''.join(reversed(uppercase))), 0),
        ('split', main(rows[0]) + main(''.join(rows[1:])), 1),
        ('empty', main(body) + '<MAIN></MAIN>', 1),
        ('nested', main(body + main('')), 1),
        ('missing-main', body, 1),
    ]:
        path = root / (name + '.html')
        path.write_text(html, encoding='utf-8')
        yield name, [path, packages], expected


def operations(src, root):
    with (src / 'events.csv').open(newline='') as file:
        header, first, *_ = csv.reader(file)
    runs = (src / 'runs.csv').read_bytes()
    for name, expected, changes in [
        ('valid', 0, {}),
        ('conflict', 1, {'status': 'failed' if first[6] != 'failed' else 'completed'}),
        ('cross-run', 1, {'run_id': 'Inventory'}),
        ('backwards', 1, {'end_ms': int(first[4]) - 1}),
        ('unknown', 1, {'run_id': 'Unknown'}),
    ]:
        folder = root / name
        folder.mkdir()
        (folder / 'runs.csv').write_bytes(runs)
        with (folder / 'events.csv').open('w', newline='') as file:
            writer = csv.DictWriter(file, fieldnames=header)
            writer.writeheader()
            row = dict(zip(header, first))
            if name in ('valid', 'conflict', 'cross-run'):
                writer.writerow(row)
            writer.writerow({**row, **changes})
        yield name, [folder], expected


if __name__ == '__main__':
    suites = {'Payload': payload, 'Guide': guide, 'Operations': operations}
    if len(sys.argv) != 4 or sys.argv[1] not in suites:
        raise SystemExit(__doc__)
    root = Path(sys.argv[2]).absolute()
    src = Path(sys.argv[3]).resolve(strict=True)
    if not src.is_dir() or root.resolve().is_relative_to(src) or 'Work' in root.resolve().parts:
        raise SystemExit('Use a new fixture directory outside the project')
    root.mkdir()
    cases = [dict(name=name, args=list(map(str, args)), expected=code)
             for name, args, code in suites[sys.argv[1]](src, root.resolve())]
    (root / 'cases.json').write_text(json.dumps(cases, indent=2) + '\n')
    for path in [*root.rglob('*'), root]:
        path.chmod(0o555 if path.is_dir() else 0o444)
