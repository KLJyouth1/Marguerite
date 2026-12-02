# tests 是包：erp/conftest.py 用绝对导入 `from tests.multitenant.conftest import ...`，
# 顶层缺 __init__.py 时该导入会解析到 C:\Python314\Lib\site-packages\tests（某包
# 安装时泄漏的杂散同名包）而不是本仓库的测试树。加上本文件后，
# `python -m pytest`（cwd=server/ 位于 sys.path[0]）优先命中本地包。
