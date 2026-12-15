"""Chope sur iPhone/iPad : yt-dlp piloté par l'app Swift.

L'app appelle `call(json)` ; les nouvelles remontent par `emit` (un dict par message).
Pas de ffmpeg sur iOS : on choisit des formats lisibles par l'iPhone (H.264, HEVC,
AV1 si l'appareil le décode, son AAC), téléchargés séparément puis assemblés
par l'app (AVFoundation). Le JavaScript exigé par YouTube passe par JavaScriptCore.
"""

import ctypes
import json
import os
import sys
import threading
import time
import urllib.request
import zipfile

UNSUPPORTED = "Ce lien n'est pas pris en charge."
PRIVATE = "Cette vidéo est privée."
LOGIN = "Ce contenu demande d'être connecté au site (comptes privés non pris en charge)."
UNAVAILABLE = "Cette vidéo n'est pas disponible (supprimée ou bloquée dans ton pays)."
OFFLINE = "Pas de connexion internet, ou le site ne répond pas."

_emit = print            # remplacé par le rappel de l'app
_run_js = None           # str -> str (JavaScriptCore)
_data_dir = None
_av1 = False


def emit(job_id, kind, **fields):
    _emit(json.dumps({'id': job_id, 'type': kind, **fields}, ensure_ascii=False))


def friendly_error(text):
    """Même traduction des erreurs que sur PC et Mac."""
    low = text.lower()
    if 'unsupported url' in low:
        return UNSUPPORTED
    if 'private video' in low or 'this video is private' in low:
        return PRIVATE
    if 'login required' in low or 'sign in to confirm' in low or '--cookies' in low:
        return LOGIN
    if 'video unavailable' in low or 'not available in your country' in low:
        return UNAVAILABLE
    if 'getaddrinfo' in low or 'unable to download webpage' in low or 'timed out' in low \
            or 'nodename nor servname' in low or 'network is unreachable' in low:
        return OFFLINE
    lines = [l for l in text.splitlines() if l.startswith('ERROR:')]
    if lines:
        return 'Erreur : ' + lines[-1][len('ERROR:'):].strip()
    return 'Le téléchargement a échoué.'


# ---------------------------------------------------------------- yt-dlp

def _ytdlp_zip():
    return os.path.join(_data_dir, 'yt-dlp.zip')


def _load_ytdlp():
    """yt-dlp mis à jour (téléchargé dans les données de l'app) s'il existe, sinon celui livré."""
    z = _ytdlp_zip()
    if os.path.isfile(z + '.new'):  # mise à jour posée au lancement précédent
        os.replace(z + '.new', z)
    if os.path.isfile(z) and z not in sys.path:
        sys.path.insert(0, z)
    import yt_dlp  # noqa: F401
    _install_javascriptcore()


def _update_ytdlp_if_due():
    """Au plus une fois par jour, comme sur PC : la nouvelle version sert au prochain lancement.

    Elle est posée à côté (yt-dlp.zip.new), jamais à la place : yt-dlp.zip est dans sys.path
    et zipimport garde les positions de l'ancien fichier, donc le remplacer casserait les
    modules chargés plus tard (« bad local file header »)."""
    stamp = os.path.join(_data_dir, 'derniere-maj.txt')
    try:
        if os.path.isfile(stamp) and time.time() - os.path.getmtime(stamp) < 24 * 3600:
            return
        from yt_dlp.version import __version__ as current
        req = urllib.request.Request('https://github.com/yt-dlp/yt-dlp/releases/latest', method='HEAD')
        with urllib.request.urlopen(req, timeout=15) as r:
            latest = r.url.rstrip('/').rsplit('/', 1)[-1]
        if latest and latest != current:
            url = f'https://github.com/yt-dlp/yt-dlp/releases/download/{latest}/yt-dlp'
            tmp = _ytdlp_zip() + '.part'
            with urllib.request.urlopen(url, timeout=60) as r, open(tmp, 'wb') as f:
                while chunk := r.read(1 << 16):
                    f.write(chunk)
            if not zipfile.is_zipfile(tmp):  # page d'erreur ou téléchargement coupé
                os.remove(tmp)
                return
            os.replace(tmp, _ytdlp_zip() + '.new')
        with open(stamp, 'w'):
            pass
    except Exception:
        pass  # hors ligne : on réessaiera au prochain lancement


def _install_javascriptcore():
    """Fournisseur yt-dlp qui résout les défis JavaScript de YouTube avec JavaScriptCore."""
    from yt_dlp.extractor.youtube.jsc._builtin.ejs import EJSBaseJCP
    from yt_dlp.extractor.youtube.jsc.provider import (
        JsChallengeProviderError, register_preference, register_provider)
    from yt_dlp.extractor.youtube.pot._provider import BuiltinIEContentProvider

    if getattr(_install_javascriptcore, 'done', False):
        return

    @register_provider
    class JavaScriptCoreJCP(EJSBaseJCP, BuiltinIEContentProvider):
        PROVIDER_NAME = 'javascriptcore'
        JS_RUNTIME_NAME = 'javascriptcore'

        @property
        def runtime_info(self):
            return None

        def is_available(self):
            return _run_js is not None and self._available

        def _run_js_runtime(self, stdin, /):
            out = _run_js(stdin)
            if not out:
                raise JsChallengeProviderError('JavaScriptCore n\'a rien renvoyé')
            return out

    @register_preference(JavaScriptCoreJCP)
    def _preference(provider, requests):
        return 1000

    _install_javascriptcore.done = True


class _Logger:
    """Garde les messages d'erreur pour les traduire ; le reste est ignoré."""

    def __init__(self):
        self.errors = []

    def debug(self, msg):
        pass

    def info(self, msg):
        pass

    def warning(self, msg):
        pass

    def error(self, msg):
        self.errors.append(msg if msg.startswith('ERROR:') else f'ERROR: {msg}')


def _ydl(logger, **params):
    from yt_dlp import YoutubeDL
    return YoutubeDL({
        'quiet': True,
        'no_warnings': True,
        'noprogress': True,
        'noplaylist': True,
        'logger': logger,
        'js_runtimes': {},  # pas de deno/node sur iOS : JavaScriptCore à la place
        'cachedir': os.path.join(_data_dir, 'cache'),
        **params,
    })


def _codecs():
    return 'avc1|hvc1|hev1|av01' if _av1 else 'avc1|hvc1|hev1'


def _playable(f):
    import re
    v = f.get('vcodec') or 'none'
    return f.get('height') and v != 'none' and re.match(f'^({_codecs()})', v)


def heights(info):
    """Résolutions lisibles par l'appareil, de la plus haute à la plus basse."""
    fmts = info.get('formats') or []
    hs = {f['height'] for f in fmts if _playable(f)}
    if not hs:
        hs = {f['height'] for f in fmts if f.get('height') and (f.get('vcodec') or 'none') != 'none'}
    return sorted(hs, reverse=True)


def video_spec(height):
    h = f'[height<={height}]' if height else ''
    c = f"[vcodec~='^({_codecs()})']"
    return (f'bv*{c}{h}+ba[acodec^=mp4a]'
            f'/b{c}[acodec^=mp4a]{h}'
            f'/b[ext=mp4]{h}/b{h}/b')


def compat_spec(height):
    """Un seul fichier MP4 qui contient déjà le son : repli quand l'app n'arrive pas à
    assembler la vidéo et le son téléchargés séparément."""
    h = f'[height<={height}]' if height else ''
    alts = ["b[ext=mp4][vcodec~='^(avc1|hvc1|hev1)'][acodec^=mp4a]", 'b[ext=mp4]']
    # D'abord un fichier envoyé d'un bloc par le site, pas des morceaux HLS/DASH recollés.
    direct = [a + '[protocol^=http][protocol!*=dash]' for a in alts]
    return '/'.join([a + h for a in direct + alts] + (alts if h else []))


AUDIO_SPEC = 'ba[acodec^=mp4a]/ba[ext=m4a]/b[acodec^=mp4a]/ba/b'


def separate_streams(selector, chosen):
    """Sélecteur pour yt-dlp : rend la vidéo et le son choisis comme deux téléchargements
    distincts (pas de fusion par ffmpeg, absent sur iOS). `chosen` reçoit les formats."""
    def select(ctx):
        for f in list(selector(ctx))[:1]:
            parts = f.get('requested_formats') or [f]
            chosen.extend(parts)
            yield from parts
    return select


def _sizes(fmts):
    return [f.get('filesize') or f.get('filesize_approx') or 0 for f in fmts]


def _speed(bps):
    if not bps:
        return ''
    for unit in ('o/s', 'Ko/s', 'Mo/s', 'Go/s'):
        if bps < 1024 or unit == 'Go/s':
            return f'{bps:.1f} {unit}' if unit != 'o/s' else f'{bps:.0f} {unit}'
        bps /= 1024


def _eta(s):
    if s is None:
        return ''
    s = int(s)
    return f'{s // 3600}:{s // 60 % 60:02d}:{s % 60:02d}' if s >= 3600 else f'{s // 60:02d}:{s % 60:02d}'


def _first_entry(info):
    if info.get('_type') == 'playlist':
        entries = [e for e in info.get('entries') or [] if e]
        if not entries:
            raise ValueError('ERROR: Aucune vidéo trouvée')
        return entries[0]
    return info


def _report(job_id, logger, e):
    text = '\n'.join(logger.errors) or str(e)
    emit(job_id, 'error', message=friendly_error(text if 'ERROR' in text else f'ERROR: {text}'))


def _download(job_id, url, kind, height, work_dir, compat=False):
    """Un seul passage de yt-dlp (analyse + téléchargement) : retraiter une analyse déjà
    faite donne des liens YouTube refusés (403)."""
    logger = _Logger()
    chosen = []
    ids, done, totals = [], [], []
    last = [0.0]

    def hook(d):
        info = d.get('info_dict') or {}
        if not ids and chosen:  # formats connus : les tailles servent au pourcentage global
            ids.extend(f.get('format_id') for f in chosen)
            totals.extend(_sizes(chosen))
            done.extend([0] * len(chosen))
            emit(job_id, 'title', title=info.get('title') or url)
        if info.get('format_id') not in ids:
            return
        i = ids.index(info['format_id'])
        if d.get('status') == 'downloading':
            done[i] = d.get('downloaded_bytes') or 0
            totals[i] = d.get('total_bytes') or d.get('total_bytes_estimate') or totals[i]
        elif d.get('status') == 'finished':
            done[i] = totals[i] = d.get('downloaded_bytes') or d.get('total_bytes') or done[i]
        now = time.monotonic()
        if now - last[0] < 0.25 and d.get('status') != 'finished':
            return
        last[0] = now
        total = sum(totals)
        pct = 100.0 * sum(done) / total if total else 0.0
        emit(job_id, 'progress', percent=min(pct, 100.0),
             speed=_speed(d.get('speed')), eta=_eta(d.get('eta')))

    try:
        emit(job_id, 'status', text='Recherche d\'une version compatible…' if compat else 'Analyse du lien…')
        with _ydl(logger, overwrites=True, progress_hooks=[hook],
                  outtmpl=os.path.join(work_dir, '%(id)s.f%(format_id)s.%(ext)s')) as ydl:
            spec = AUDIO_SPEC if kind == 'audio' else compat_spec(height) if compat else video_spec(height)
            ydl.format_selector = separate_streams(ydl.build_format_selector(spec), chosen)
            info = _first_entry(ydl.extract_info(url, download=True))
            if logger.errors:
                raise ValueError('\n'.join(logger.errors))
            base = os.path.basename(ydl.prepare_filename(info, outtmpl='%(title).150B [%(id)s]'))
        downloads = info.get('requested_downloads') or []
        files = [d.get('filepath') for d in downloads]
        if not files or not all(f and os.path.isfile(f) for f in files):
            raise ValueError('ERROR: Le fichier téléchargé est introuvable.')
        emit(job_id, 'downloaded', files=files, base=base, title=info.get('title') or url,
             duration=info.get('duration'),
             video=[(d.get('vcodec') or 'none') != 'none' for d in downloads],
             audio=[(d.get('acodec') or 'none') != 'none' for d in downloads])
    except BaseException as e:  # noqa: BLE001 — tout doit remonter à l'app
        _report(job_id, logger, e)


def _analyze(job_id, url):
    """Titre et résolutions disponibles (réglage « Me demander la résolution »)."""
    logger = _Logger()
    try:
        with _ydl(logger) as ydl:
            info = _first_entry(ydl.extract_info(url, download=False))
        emit(job_id, 'analyzed', title=info.get('title') or url, heights=heights(info))
    except BaseException as e:  # noqa: BLE001
        _report(job_id, logger, e)


# ---------------------------------------------------------------- entrée

def setup(emit_fn, run_js, data_dir, av1):
    """Prépare yt-dlp ; `emit_fn(str)` et `run_js(str) -> str` sont fournis par l'app."""
    global _emit, _run_js, _data_dir, _av1
    _emit, _run_js, _data_dir, _av1 = emit_fn, run_js, data_dir, av1
    os.makedirs(data_dir, exist_ok=True)
    try:
        import certifi
        os.environ.setdefault('SSL_CERT_FILE', certifi.where())
    except ImportError:
        pass
    _load_ytdlp()
    threading.Thread(target=_update_ytdlp_if_due, daemon=True).start()


def _native_callbacks(emit_addr, run_js_addr, free_addr):
    """Fonctions C de l'app → fonctions Python."""
    emit_c = ctypes.CFUNCTYPE(None, ctypes.c_char_p)(emit_addr)
    run_c = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_char_p)(run_js_addr)
    free_c = ctypes.CFUNCTYPE(None, ctypes.c_void_p)(free_addr)

    def emit_fn(s):
        emit_c(s.encode('utf-8'))

    def run_js(src):
        p = run_c(src.encode('utf-8'))
        if not p:
            return ''
        try:
            return ctypes.string_at(p).decode('utf-8')
        finally:
            free_c(p)

    return emit_fn, run_js


def call(request):
    """Point d'entrée unique de l'app : une requête JSON, une réponse JSON."""
    r = json.loads(request)
    op = r.get('op')
    try:
        if op == 'setup':
            emit_fn, run_js = _native_callbacks(r['emit'], r['run_js'], r['free'])
            setup(emit_fn, run_js, r['data_dir'], r.get('av1', False))
            from yt_dlp.version import __version__
            return json.dumps({'ok': True, 'version': __version__})
        if op == 'analyze':
            threading.Thread(target=_analyze, args=(r['id'], r['url']), daemon=True).start()
        elif op == 'start':
            args = (r['id'], r['url'], r['kind'], r.get('height'), r['work_dir'], r.get('compat', False))
            threading.Thread(target=_download, args=args, daemon=True).start()
        else:
            return json.dumps({'ok': False, 'error': f'opération inconnue : {op}'})
        return json.dumps({'ok': True})
    except BaseException as e:  # noqa: BLE001
        return json.dumps({'ok': False, 'error': str(e)})
