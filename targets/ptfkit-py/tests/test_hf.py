"""Verify the Hugging Face model download and cache contract."""

from __future__ import annotations

import json
from hashlib import sha256
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from importlib.util import find_spec
from threading import Thread
from typing import TYPE_CHECKING
from urllib.parse import urlsplit

import pytest

from ptfkit.models import Euptf2


if TYPE_CHECKING:
    from collections.abc import Iterator
    from pathlib import Path


REPOSITORY = 'example/ptfkit-fixture'
REVISION = 'a' * 40
FILES = {'weights/forest.npy': b'forest fixture', 'LICENSE': b'license fixture'}


@pytest.fixture
def hub(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[tuple[Path, list[str]]]:
    if find_spec('huggingface_hub') is None:
        pytest.skip('ptfkit[hf] is not installed')
    from huggingface_hub import constants, file_download  # noqa: PLC0415

    requests: list[str] = []
    blob_ids = {name: sha256(content).hexdigest() for name, content in FILES.items()}
    model_info = {'id': REPOSITORY, 'sha': REVISION, 'siblings': [{'rfilename': n} for n in FILES]}
    tree = [
        {'type': 'file', 'path': name, 'size': len(content), 'oid': blob_ids[name]}
        for name, content in FILES.items()
    ]
    resolve = f'/{REPOSITORY}/resolve/{REVISION}/'
    api = f'/api/models/{REPOSITORY}'
    routes = {
        f'{api}/revision/{REVISION}': (json.dumps(model_info).encode(), 'application/json', ''),
        f'{api}/tree/{REVISION}': (json.dumps(tree).encode(), 'application/json', ''),
        **{
            f'{resolve}{name}': (content, 'application/octet-stream', blob_ids[name])
            for name, content in FILES.items()
        },
    }

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            self.respond(send_body=True)

        def do_HEAD(self) -> None:
            self.respond(send_body=False)

        def log_message(self, format: str, *args: object) -> None:  # noqa: A002
            pass

        def respond(self, *, send_body: bool) -> None:
            path = urlsplit(self.path).path
            requests.append(path)
            if path not in routes:
                self.send_error(HTTPStatus.NOT_FOUND)
                return
            content, content_type, blob_id = routes[path]
            self.send_response(HTTPStatus.OK)
            self.send_header('Content-Type', content_type)
            self.send_header('Content-Length', str(len(content)))
            self.send_header('X-Repo-Commit', REVISION)
            self.send_header('X-Revision', REVISION)
            if blob_id:
                self.send_header('ETag', f'"{blob_id}"')
            self.end_headers()
            if send_body:
                self.wfile.write(content)

    with ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
        endpoint = f'http://127.0.0.1:{server.server_port}'
        url_template = endpoint + '/{repo_id}/resolve/{revision}/{filename}'
        monkeypatch.setattr(constants, 'ENDPOINT', endpoint)
        monkeypatch.setattr(constants, 'HUGGINGFACE_CO_URL_TEMPLATE', url_template)
        # Hub 0.x reads its own copy of this template.
        monkeypatch.setattr(
            file_download, 'HUGGINGFACE_CO_URL_TEMPLATE', url_template, raising=False
        )
        monkeypatch.setattr(constants, 'HF_HUB_CACHE', str(tmp_path))
        monkeypatch.setattr(constants, 'HF_HUB_OFFLINE', False)
        monkeypatch.setattr(constants, 'HF_HUB_DISABLE_IMPLICIT_TOKEN', True)
        monkeypatch.setattr(Euptf2, '_hf_source', (REPOSITORY, REVISION, tuple(FILES)))
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            snapshot = tmp_path.joinpath('models--example--ptfkit-fixture', 'snapshots', REVISION)
            yield snapshot, requests
        finally:
            server.shutdown()
            thread.join()


def test_download_populates_cache_then_reuses_it(hub: tuple[Path, list[str]]) -> None:
    snapshot, requests = hub
    assert Euptf2.download()._directory == snapshot  # noqa: SLF001
    assert {name: snapshot.joinpath(name).read_bytes() for name in FILES} == FILES
    assert f'/{REPOSITORY}/resolve/{REVISION}/weights/forest.npy' in requests

    requests.clear()
    assert Euptf2.download()._directory == snapshot  # noqa: SLF001
    assert requests == []


def test_download_fills_a_partial_cache(hub: tuple[Path, list[str]]) -> None:
    snapshot, requests = hub
    first = snapshot / 'weights/forest.npy'
    first.parent.mkdir(parents=True)
    first.write_bytes(FILES['weights/forest.npy'])

    assert Euptf2.download()._directory == snapshot  # noqa: SLF001
    assert snapshot.joinpath('LICENSE').read_bytes() == FILES['LICENSE']
    assert f'/{REPOSITORY}/resolve/{REVISION}/LICENSE' in requests


@pytest.mark.usefixtures('hub')
def test_download_rejects_an_incomplete_snapshot(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(Euptf2, '_hf_source', (REPOSITORY, REVISION, (*FILES, 'missing.npy')))

    with pytest.raises(FileNotFoundError, match=r'missing\.npy'):
        Euptf2.download()
