"""Extract only the pinned upstream helper. Never patch the developer's checkout."""
import os
from pathlib import Path
import subprocess as sp
import tarfile
from io import BytesIO

REV = '0232677f5b469b1f0e5ae4ea690107b0c082ad11'
URL = 'https://github.com/Luch-stream/luch-linux.git'
root = Path(__file__).resolve().parents[1]
target = root / 'target'
repo = Path(os.environ.get('LUCH_SRC', target / 'luch.git')).expanduser()
if 'LUCH_SRC' not in os.environ:
    if not repo.exists():
        sp.run(['git', 'init', '--bare', repo], check=True)
    if sp.run(['git', '-C', repo, 'cat-file', '-e', REV], stderr=sp.DEVNULL).returncode:
        sp.run(['git', '-C', repo, 'fetch', '--depth=1', URL, REV], check=True)
archive = sp.check_output(['git', '-C', repo, 'archive', REV, 'luch-kms', 'Cargo.lock', 'LICENSE'])
source = target / 'luch-src'
with tarfile.open(fileobj=BytesIO(archive)) as files:
    files.extractall(source, filter='data')
helper = source / 'luch-kms'
# Start with upstream's dependency versions, then let Cargo prune unrelated workspace packages.
(helper / 'Cargo.lock').write_bytes((source / 'Cargo.lock').read_bytes())
sp.run(['git', 'apply', '--no-index', root / 'capture/raw-nv12.patch'], cwd=helper,
       env={**os.environ, 'GIT_CEILING_DIRECTORIES': str(source)}, check=True)
if 'raw_packet(' not in (helper / 'src/kms.c').read_text():
    raise SystemExit('Luch RAW patch not applied')
