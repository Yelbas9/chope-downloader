"""Essais de chope_ios.py sur le Mac (réseau), node jouant le rôle de JavaScriptCore.

    python3 ios/tests/test_chope_ios.py
"""

import io
import json
import os
import subprocess
import sys
import tempfile
import threading
import urllib.request
import zipfile

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, '..', 'app'), os.path.join(HERE, '..', 'vendor', 'app_packages')]

import chope_ios  # noqa: E402

events = []
done = threading.Event()


def emit(s):
    m = json.loads(s)
    events.append(m)
    if m['type'] in ('downloaded', 'analyzed', 'error'):
        done.set()


def node(src):
    return subprocess.run(['node', '-'], input=src, capture_output=True, text=True, check=True).stdout


def run(op, **kw):
    events.clear()
    done.clear()
    chope_ios._analyze(**kw) if op == 'analyze' else chope_ios._download(**kw)
    assert done.is_set(), events
    return events[-1]


def _zip(marker, prefix=b''):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, 'w') as z:
        z.writestr('chope_essai_a.py', 'X = 1\n')
        z.writestr('chope_essai_b.py', f'MARQUE = {marker!r}\n' + '# remplissage\n' * len(marker) * 50)
    return prefix + buf.getvalue()


def update_staged():
    """La mise à jour quotidienne ne touche pas au yt-dlp.zip en cours d'usage (zipimport
    garderait les positions de l'ancien fichier : « bad local file header ») ; elle est
    posée en yt-dlp.zip.new et prise au lancement suivant (sans réseau)."""
    class Resp(io.BytesIO):
        url = 'https://github.com/yt-dlp/yt-dlp/releases/tag/2099.01.01'

    data = tempfile.mkdtemp()
    real_urlopen, chope_ios._data_dir = urllib.request.urlopen, data
    z = chope_ios._ytdlp_zip()
    with open(z, 'wb') as f:
        f.write(_zip('ancien'))
    sys.path.insert(0, z)
    try:
        import chope_essai_a  # noqa: F401 — zip en usage, comme yt-dlp au lancement
        # Réponse qui n'est pas un zip (page d'erreur) : rien n'est posé, on réessaiera.
        urllib.request.urlopen = lambda *a, **k: Resp(b'<html>erreur</html>')
        chope_ios._update_ytdlp_if_due()
        assert not os.path.exists(z + '.new') and not os.path.exists(z + '.part')
        assert not os.path.exists(os.path.join(data, 'derniere-maj.txt'))
        # Vraie mise à jour (exécutable yt-dlp : zip précédé d'une ligne #!).
        urllib.request.urlopen = lambda *a, **k: Resp(_zip('nouveau', b'#!/usr/bin/env python3\n'))
        chope_ios._update_ytdlp_if_due()
        assert os.path.exists(z + '.new')
        import chope_essai_b  # module chargé plus tard dans le même lancement : doit marcher
        assert chope_essai_b.MARQUE == 'ancien'
    finally:
        urllib.request.urlopen = real_urlopen
        sys.path.remove(z)
        sys.path_importer_cache.pop(z, None)
        for m in ('chope_essai_a', 'chope_essai_b'):
            sys.modules.pop(m, None)
        import zipimport
        zipimport._zip_directory_cache.pop(z, None)  # nouveau processus : cache vide
    # Lancement suivant : la nouvelle version remplace l'ancienne avant d'entrer dans sys.path.
    chope_ios._load_ytdlp()
    try:
        assert not os.path.exists(z + '.new') and sys.path[0] == z
        import chope_essai_b  # noqa: F811
        assert chope_essai_b.MARQUE == 'nouveau'
    finally:
        sys.path.remove(z)
        sys.modules.pop('chope_essai_b', None)
    print('mise à jour de yt-dlp : OK')


def main():
    update_staged()
    data = tempfile.mkdtemp()
    chope_ios.setup(emit, node, data, av1=False)
    zoo = 'https://www.youtube.com/watch?v=jNQXAC9IVRw'

    a = run('analyze', job_id='a', url=zoo)
    assert a['type'] == 'analyzed' and a['title'] == 'Me at the zoo' and a['heights'], a
    print('analyse :', a['heights'])

    work = tempfile.mkdtemp()
    v = run('download', job_id='v', url=zoo, kind='video', height=None, work_dir=work)
    assert v['type'] == 'downloaded', v
    assert any(v['video']) and any(v['audio']), v
    assert all(os.path.getsize(f) > 0 for f in v['files'])
    print('vidéo :', v['base'], [os.path.basename(f) for f in v['files']])

    # 480p : YouTube ne la propose qu'en flux séparés → vidéo H.264 seule + son AAC seul.
    bbb = run('download', job_id='b', url='https://www.youtube.com/watch?v=aqz-KE-bpKQ', kind='video',
              height=480, work_dir=work)
    assert bbb['type'] == 'downloaded', bbb
    assert bbb['video'] == [True, False] and bbb['audio'] == [False, True], bbb
    assert bbb['files'][0].endswith('.mp4') and bbb['files'][1].endswith('.m4a'), bbb
    progress = [e['percent'] for e in events if e['type'] == 'progress']
    assert any(0 < p < 100 for p in progress) and progress == sorted(progress), progress
    print('vidéo 480p :', [os.path.basename(f) for f in bbb['files']])

    # Repli quand l'app n'assemble pas vidéo + son : un seul MP4 qui contient déjà le son.
    c = run('download', job_id='c', url=zoo, kind='video', height=None, work_dir=work, compat=True)
    assert c['type'] == 'downloaded' and c['video'] == [True] and c['audio'] == [True], c
    assert c['files'][0].endswith('.mp4'), c
    print('version compatible :', os.path.basename(c['files'][0]))

    au = run('download', job_id='m', url=zoo, kind='audio', height=None, work_dir=work)
    assert au['type'] == 'downloaded' and len(au['files']) == 1 and au['files'][0].endswith('.m4a'), au
    print('audio :', os.path.basename(au['files'][0]))

    bad = run('download', job_id='x', url='https://exemple.invalid/rien', kind='video', height=None, work_dir=work)
    assert bad['type'] == 'error' and 'Traceback' not in bad['message'], bad
    print('erreur :', bad['message'])
    print('OK')


if __name__ == '__main__':
    main()
