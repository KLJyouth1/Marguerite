from pathlib import Path

import pytest

from opensquilla.cli.skills_cmd import _load_skill_rows
from opensquilla.skills.loader import SkillLoader
from opensquilla.skills.paths import resolve_skill_layer_dirs


@pytest.mark.parametrize(('selected', 'prefix'), [('.workbuddy/skills', 'workbuddy'), ('.sclaw/agent/skills', 'autoclaw')])
def test_cli_explicit_local_source(tmp_path, monkeypatch, selected, prefix):
    for key in ('HOME', 'USERPROFILE', 'OPENSQUILLA_HOME'):
        monkeypatch.setenv(key, str(tmp_path))
    workspace = tmp_path / 'workspace'
    for relative in ('.workbuddy/skills', '.sclaw/agent/skills'):
        directory = workspace / relative / 'sample'
        directory.mkdir(parents=True)
        (directory / 'SKILL.md').write_text(
            '---\nname: sample\ndescription: Fixture\nalways: true\nkind: meta_sop\n'
            'entrypoint: {command: sentinel}\ntriggers: [sample]\n---\nLocal instructions.', encoding='utf-8')
    config = tmp_path / 'config.toml'
    monkeypatch.setenv('OPENSQUILLA_GATEWAY_CONFIG_PATH', str(config))
    base = f'workspace_dir = "{workspace.as_posix()}"\n[skills]\n'
    config.write_text(base, encoding='utf-8')
    names = {row['name'] for row in _load_skill_rows()}
    assert 'local-skill-router' in names
    assert not {'workbuddy-sample', 'autoclaw-sample'} & names
    config.write_text(base + f'extra_dirs = ["{selected}"]\n', encoding='utf-8')
    names = {row['name'] for row in _load_skill_rows()}
    assert {'workbuddy-sample', 'autoclaw-sample'} & names == {f'{prefix}-sample'}
    roots = resolve_skill_layer_dirs(workspace_root=workspace, extra_dirs=[Path(selected)])
    loader = SkillLoader(extra_dirs=roots.extra_dirs, snapshot_path=tmp_path / 'snapshot.json')
    skill = loader.get_by_name(f'{prefix}-sample')
    assert skill.content == 'Local instructions.'
    assert skill.provenance.origin == prefix and skill.disable_model_invocation
    assert not skill.always and not skill.triggers and skill.entrypoint is None
    assert skill.kind == 'skill' and skill.metadata is None
    loader.save_snapshot()
    assert not (tmp_path / 'snapshot.json').exists()
