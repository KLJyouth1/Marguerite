import json
import os
import sqlite3
from contextlib import closing, contextmanager
from typing import Annotated, Callable
from uuid import uuid4

from fastapi import APIRouter, Depends, HTTPException, Response
from pydantic import BaseModel, Field, StringConstraints

from marguerite_workbench.engine import Workbench
from marguerite_workbench.models import ResearchResult


ProjectId = Annotated[str, StringConstraints(min_length=1, pattern=r'\S')]


class SaveRequest(BaseModel):
    result: ResearchResult
    selected_indices: list[Annotated[int, Field(strict=True, ge=0)]] | None = None


class HistoryRecord(SaveRequest):
    id: str
    selected_indices: list[int]


class ResearchHistory:
    def __init__(self, workbench: Workbench, project_id: str):
        if not project_id.strip():
            raise ValueError('project_id must not be blank')
        self.path = workbench.data_dir / 'research_history.sqlite3'
        self.scope = (os.path.normcase(str(workbench.workspace.resolve())), project_id)

    @contextmanager
    def _connect(self):
        with closing(sqlite3.connect(self.path)) as db, db:
            db.execute('''CREATE TABLE IF NOT EXISTS history (
                workspace TEXT NOT NULL, project TEXT NOT NULL, id TEXT NOT NULL,
                result TEXT NOT NULL, selected TEXT NOT NULL,
                PRIMARY KEY (workspace, project, id))''')
            yield db

    def save(self, result: ResearchResult, *, selected_indices: list[int] | None = None) -> str:
        if selected_indices is None:
            selected_indices = [i for i, row in enumerate(result.results) if row.get('selected') is True]
        if any(type(i) is not int or not 0 <= i < len(result.results) for i in selected_indices):
            raise ValueError('selected_indices must refer to entries in result.results')
        indices = list(dict.fromkeys(selected_indices))
        record_id = uuid4().hex
        with self._connect() as db:
            db.execute('INSERT INTO history VALUES (?, ?, ?, ?, ?)',
                       (*self.scope, record_id, result.model_dump_json(), json.dumps(indices)))
        return record_id

    def list_records(self) -> list[dict]:
        with self._connect() as db:
            rows = db.execute("SELECT id, json_extract(result, '$.query') FROM history "
                              'WHERE workspace=? AND project=? ORDER BY rowid DESC', self.scope)
            return [dict(id=key, query=query) for key, query in rows]

    def get(self, record_id: str) -> HistoryRecord | None:
        with self._connect() as db:
            row = db.execute('SELECT result, selected FROM history WHERE workspace=? AND project=? AND id=?',
                             (*self.scope, record_id)).fetchone()
        if row is None:
            return None
        return HistoryRecord(id=record_id, result=ResearchResult.model_validate_json(row[0]),
                             selected_indices=json.loads(row[1]))

    def selected_evidence(self) -> list[dict]:
        with self._connect() as db:
            rows = db.execute('''SELECT json_extract(history.result, '$.results[' || item.value || ']')
                FROM history, json_each(history.selected) AS item
                WHERE workspace=? AND project=? ORDER BY history.rowid DESC, item.key''', self.scope)
            return [json.loads(value) for value, in rows]

    def delete(self, record_id: str) -> bool:
        with self._connect() as db:
            return db.execute('DELETE FROM history WHERE workspace=? AND project=? AND id=?',
                              (*self.scope, record_id)).rowcount == 1


def make_router(wb: Callable) -> APIRouter:
    router = APIRouter(prefix='/api/research/history/{project_id}', tags=['research history'])

    def scoped(project_id: ProjectId, workbench: Workbench = Depends(wb)) -> ResearchHistory:
        return ResearchHistory(workbench, project_id)

    @router.post('', status_code=201)
    def save(body: SaveRequest, history: ResearchHistory = Depends(scoped)):
        try:
            return {'id': history.save(body.result, selected_indices=body.selected_indices)}
        except ValueError as exc:
            raise HTTPException(422, str(exc)) from exc

    @router.get('')
    def records(history: ResearchHistory = Depends(scoped)) -> list[dict]:
        return history.list_records()

    @router.get('/selected-evidence')
    def selected(history: ResearchHistory = Depends(scoped)) -> list[dict]:
        return history.selected_evidence()

    @router.get('/{record_id}')
    def get(record_id: str, history: ResearchHistory = Depends(scoped)) -> HistoryRecord:
        record = history.get(record_id)
        if record is None:
            raise HTTPException(404, 'Research history record not found')
        return record

    @router.delete('/{record_id}', status_code=204)
    def delete(record_id: str, history: ResearchHistory = Depends(scoped)) -> Response:
        if not history.delete(record_id):
            raise HTTPException(404, 'Research history record not found')
        return Response(status_code=204)

    return router
