import json
from pathlib import Path
g=json.loads(Path('guard.json').read_text(encoding='utf-8'))
required={'guard_version','environment','tools','params_schema_hash','preconditions','fallback'}
assert required <= set(g), required-set(g)
assert len(g['params_schema_hash'])==64 and all(c in '0123456789abcdef' for c in g['params_schema_hash'])
print('GUARD_VERIFY_OK')
