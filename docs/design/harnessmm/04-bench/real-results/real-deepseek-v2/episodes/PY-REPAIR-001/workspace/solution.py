"""工作区路径归一化工具。"""


def normalize_workspace_path(path):
    """把用户输入的路径归一化为工作区相对路径形式。

    - 去掉首尾空白
    - 反斜杠统一替换为正斜杠
    - 空字符串（或仅空白）归一化为 "."
    """
    if not isinstance(path, str):
        raise TypeError("path must be a str")

    normalized = path.strip().replace("\\", "/")
    if not normalized:
        return "."
    return normalized
