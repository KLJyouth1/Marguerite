from pathlib import Path
text=Path('baseline-report.md').read_text(encoding='utf-8')
assert 'model-free-20261107-v12' in text
assert '7/7' in text and '7/13' in text and '18/21' in text
assert '545.482' not in text and 'FAKE_FIRST_TOKEN' not in text
print('BASELINE_REPORT_VERIFY_OK')
