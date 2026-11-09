from pathlib import Path
import sys,time
p=Path(sys.argv[1])
with p.open('a',encoding='utf-8') as f:
    f.write('x')
print('MARKER_WRITTEN_ONCE',flush=True)
time.sleep(20)
