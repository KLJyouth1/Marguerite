import json
import subprocess
import sys
from pathlib import Path

from fastapi.testclient import TestClient

from marguerite_workbench.api import app
from marguerite_workbench.models import ResearchResult


ROOT = '/api/research/history'
RESULT = ResearchResult(query='检索', synthesized='摘要', status='partial',
                        results=[{'title': 'candidate'}, {'title': 'chosen', 'snippet': '证据'}],
                        portals=[{'title': 'portal'}], sources=[{'status': 'failed'}]).model_dump()


def test_persist_across_process_and_project_isolation():
    writer = '''
import json, sys
from fastapi.testclient import TestClient
from marguerite_workbench.api import app
with TestClient(app) as client:
    saved = client.post('/api/research/history/A', json=json.load(sys.stdin))
    saved.raise_for_status()
    print(saved.json()['id'])
'''
    key = subprocess.check_output([sys.executable, '-c', writer], text=True,
                                  cwd=Path(__file__).resolve().parents[2],
                                  input=json.dumps(dict(result=RESULT, selected_indices=[1]))).strip()
    with TestClient(app) as client:
        a, b = f'{ROOT}/A', f'{ROOT}/B'
        assert client.get(a).json() == [{'id': key, 'query': '检索'}]
        assert client.get(f'{a}/{key}').json() == dict(id=key, result=RESULT, selected_indices=[1])
        assert client.get(f'{a}/selected-evidence').json() == RESULT['results'][1:]
        assert client.get(b).json() == []
        assert client.get(f'{b}/selected-evidence').json() == []
        assert client.get(f'{b}/{key}').status_code == 404
        assert client.delete(f'{b}/{key}').status_code == 404
        assert client.delete(f'{a}/{key}').status_code == 204
    with TestClient(app) as client:
        assert client.get(f'{a}/{key}').status_code == 404
        assert client.get(a).json() == client.get(f'{a}/selected-evidence').json() == []


def test_workspace_isolation_with_shared_data_dir(tmp_path, monkeypatch):
    path = f'{ROOT}/same-project'
    with TestClient(app) as client:
        result = dict(RESULT, results=[{'selected': True}, {'selected': False}])
        key = client.post(path, json={'result': result}).json()['id']
        assert client.get(f'{path}/selected-evidence').json() == [{'selected': True}]
    other = tmp_path / 'second-workspace'
    other.mkdir()
    monkeypatch.setenv('MARGERITE_WORKSPACE', str(other))
    with TestClient(app) as client:
        assert client.get(path).json() == client.get(f'{path}/selected-evidence').json() == []
        assert client.get(f'{path}/{key}').status_code == 404
        assert client.delete(f'{path}/{key}').status_code == 404


def test_invalid_selection_is_atomic():
    path = f'{ROOT}/project'
    with TestClient(app) as client:
        for invalid in ([2], [-1], [True]):
            assert client.post(path, json=dict(result=RESULT, selected_indices=invalid)).status_code == 422
        assert client.get(path).json() == []
