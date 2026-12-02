"""pytest 路径引导：让 `app.*` 包从 `server/` 解析。

与 `server/app/guardian/selfcheck.py` 的做法一致（把 `server/`
放进 sys.path），只做路径引导，不改任何业务代码。
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
