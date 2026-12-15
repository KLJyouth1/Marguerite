"""Workspace path normalization helpers."""


def normalize_workspace_path(path):
    """Normalize a workspace-relative path to forward-slash form.

    - strips surrounding whitespace
    - converts backslashes to forward slashes
    - empty (or whitespace-only) input normalizes to '.'
    """
    if path is None:
        return '.'
    cleaned = str(path).strip().replace('\\', '/')
    if not cleaned:
        return '.'
    return cleaned
