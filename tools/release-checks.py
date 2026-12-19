"""Usage: python3 -I -B tools/release-checks.py PROJECT NEW_FIXTURE_DIR"""
import csv
import io
import json
import re
import sys
from collections import Counter
from copy import deepcopy
from hashlib import sha256
from itertools import product
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique(pairs):
    obj = dict(pairs)
    require(len(obj) == len(pairs), 'Duplicate JSON field')
    return obj


def footprint(records):
    builds = {}
    sizes = {}
    manifests = {}
    for row in records:
        key = row['version'], row['platform'], row['arch']
        require(key not in builds, 'Duplicate target')
        files = {}
        for item in [row, *row['files']]:
            archive = item is row
            size = item['asarBytes' if archive else 'bytes']
            digest = item['asarSha256' if archive else 'sha256']
            require(type(size) is int and size >= 0 and re.fullmatch('[a-fA-F0-9]{64}', digest),
                    'Invalid byte count or digest')
            require(sizes.setdefault(digest.lower(), size) == size, 'Inconsistent digest size')
            if not archive:
                path = item['path']
                require(isinstance(path, str) and path.strip() and path not in files, 'Invalid or duplicate path')
                files[path] = size, digest.lower()
        overhead = row['asarBytes'] - sum(size for size, _ in files.values())
        require(manifests.setdefault(row['asarSha256'].lower(), files) == files,
                'Conflicting file lists for one archive')
        package = row['packageBytes']
        require(files and overhead >= 0 and type(package) is int and package >= 0, 'Invalid inventory')
        deps = {p:v for p,v in files.items() if 'node_modules' in p.split('/')[:-1]}
        builds[key] = row['asarBytes'], overhead, package, deps
    targets = list(product(('darwin','linux'), ('arm64','x64')))
    require(set(builds) == {(v,*t) for v in ('previous','candidate') for t in targets}, 'Wrong target set')
    installers, deltas, changed = {}, set(), False
    for target in targets:
        old, new = (builds[(v,*target)] for v in ('previous','candidate'))
        deltas.add((new[0]-old[0], new[1]-old[1]))
        installers['-'.join(target)] = new[2]-old[2]
        changed |= old[3] != new[3]
    require(len(deltas) == 1, 'Inconsistent growth across targets')
    growth, overhead = deltas.pop()
    return dict(growth_bytes=growth, overhead_growth_bytes=overhead, headroom_bytes=8192-growth,
                dependencies_changed=changed, installers=installers)


def operations(runs, events):
    outcomes, durations, seen, edges = {}, {}, {}, Counter()
    require(runs[0] == 'run_id start_ms observed_end_ms outcome'.split(), 'Invalid runs header')
    require(events[0] == 'run_id event_id role tool start_ms end_ms status'.split(), 'Invalid events header')
    for key, start, end, outcome in runs[1:]:
        require(key.strip() and key not in outcomes and outcome.strip() and int(start)<=int(end), 'Invalid run')
        outcomes[key] = outcome
        durations[key] = int(end)-int(start)
    for row in events[1:]:
        key, event, role, tool, start, end, status = row
        require(key in outcomes and all(str(x).strip() for x in row) and status in ('completed','failed')
                and int(start)<=int(end), 'Invalid event')
        if event in seen:
            require(row == seen[event], 'Conflicting replay')
            continue
        seen[event] = row
        edges[int(start)] += 1
        edges[int(end)] -= 1
    active = union = last = 0
    for point in sorted(edges):
        if active:
            union += point-last
        active += edges[point]
        last = point
    raw = len(events)-1
    return dict(raw=raw, replays=raw-len(seen), unique=len(seen),
                failed_calls=sum(r[-1]=='failed' for r in seen.values()), global_union_ms=union,
                outcomes=outcomes, planning_saved_ms=durations['Planning']-durations['Rerun'])


def csv_bytes(rows):
    buf = io.StringIO(newline='')
    csv.writer(buf).writerows(rows)
    return buf.getvalue().encode()


def nested_inventory(rows):
    # Keep root dependencies identical so only a nested change can flip the flag.
    variant = []
    for row in rows:
        files = {'main.js': b'app', 'node_modules/base/index.js': b'base'}
        if row['version'] == 'candidate':
            files['src/node_modules/added/index.js'] = b'added'
        archive = bytes(512) + b''.join(files.values())
        entries = [dict(path=p, bytes=len(b), sha256=sha256(b).hexdigest(), executable=False)
                   for p,b in files.items()]
        variant.append(dict(row, files=entries, asarBytes=len(archive),
                            asarSha256=sha256(archive).hexdigest()))
    return variant


def generate(project, dest):
    project = project.resolve(strict=True)
    src = project/'inputs'
    require(src.is_dir() and not src.is_symlink(), 'Expected a regular inputs directory')
    require(dest.name not in ('', '.', '..'), 'Expected a fresh directory name')
    root = dest.parent.resolve(strict=True)/dest.name
    require(project not in root.parents and project != root, 'Keep fixtures outside the project')
    data = {}
    for name in ('inventory.json','runs.csv','events.csv'):
        path = src/name
        require(not path.is_symlink() and path.is_file() and path.stat().st_nlink == 1
                and path.stat().st_size <= 16_000_000, 'Unsafe or missing input: '+name)
        data[name] = path.read_bytes()
    rows = json.loads(data['inventory.json'], object_pairs_hook=unique)
    runs, events = (list(csv.reader(io.StringIO(data[name].decode()), strict=True))
                    for name in ('runs.csv','events.csv'))
    original, metrics = footprint(rows), operations(runs,events)
    root.mkdir(mode=0o700)
    cases = []

    def add(script, label, files, expected=None):
        folder = root/str(len(cases)+1)
        folder.mkdir()
        for name, content in files.items():
            path = folder/name
            path.write_bytes(content)
            path.chmod(0o444)
        folder.chmod(0o555)
        case = dict(name=label, args=[script+'.py',str(folder)], expected='nonzero')
        if expected is not None:
            case.update(expected=0, expectedJson=expected)
        cases.append(case)

    add('footprint','Release inventory',data,original)
    for label in ('Reused archive hash with different sizes','Duplicate file path','Reversed release comparison'):
        variant = deepcopy(rows)
        expected = None
        if label.startswith('Reused'):
            other = next((r for r in variant[1:] if r['asarBytes'] != variant[0]['asarBytes']), None)
            if other is None:
                for r in variant:
                    if r['version'] == 'candidate':
                        r['asarBytes'] += 1
                other = next(r for r in variant if r['version'] != variant[0]['version'])
            variant[0]['asarSha256'] = other['asarSha256']
        elif label.startswith('Duplicate'):
            variant[0]['files'].append(variant[0]['files'][0])
        else:
            for r in variant:
                r['version'] = 'candidate' if r['version']=='previous' else 'previous'
            variant.sort(key=lambda r:r['version'])
            expected = footprint(variant)
        add('footprint',label,{'inventory.json':json.dumps(variant).encode()},expected)

    add('operations','Session exports',data,metrics)
    small = [runs[0], ['Planning',100,150,'done'], ['Rerun',105,185,'partial']]
    calls = [events[0], ['Rerun','c','Chief','Command',110,133,'completed'],
             ['Planning','a','Chief','dispatch',100,120,'completed'],
             ['Planning','b','Chief','Command',102,105,'failed'],
             ['Rerun','d','Chief','Command',133,140,'completed'],
             ['Rerun','e','Chief','Command',175,175,'completed']]
    calls.append(calls[3].copy())
    for label in ('Nested calls, replay and adjacent intervals','Conflicting replay','Unknown run'):
        variant = deepcopy(calls)
        expected = None
        if label.startswith('Nested'):
            expected = operations(small,variant)
        elif label.startswith('Conflicting'):
            variant[-1][-1] = 'completed'
        else:
            variant[1][0] = 'Unknown'
        add('operations',label,{'runs.csv':csv_bytes(small),'events.csv':csv_bytes(variant)},expected)
    nested = nested_inventory(rows)
    add('footprint','Nested node_modules addition',{'inventory.json':json.dumps(nested).encode()},footprint(nested))
    conflict = deepcopy(nested)
    conflict[0]['files'][1]['path'] = 'node_modules/next/index.js'
    add('footprint','Conflicting file lists for one archive hash',{'inventory.json':json.dumps(conflict).encode()})
    for row in nested:
        if row['version'] == 'candidate':
            row['files'][1]['bytes'] += 1
    add('footprint','Reused file hash with different sizes',{'inventory.json':json.dumps(nested).encode()})
    root.chmod(0o555)
    return cases


if __name__ == '__main__':
    if len(sys.argv)!=3:
        raise SystemExit(__doc__)
    try:
        print(json.dumps(generate(Path(sys.argv[1]),Path(sys.argv[2])),indent=2))
    except (OSError,ValueError,TypeError,KeyError,IndexError,csv.Error) as error:
        raise SystemExit(f'Cannot generate release fixtures: {error}')
