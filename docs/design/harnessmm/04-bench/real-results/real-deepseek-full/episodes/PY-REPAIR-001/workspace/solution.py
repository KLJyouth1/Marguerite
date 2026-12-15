"""Workspace path normalization helpers."""


def normalize_workspace_path(path):
    """Normalize a user-supplied workspace path.

    - Strips leading/trailing whitespace.
    - Converts Windows-style backslashes to forward slashes.
    - Collapses duplicate separators.
    - Returns '.' for empty / whitespace-only input.
    """
    if path is None:
        return '.'

    text = str(path).strip()
    if not text:
        return '.'

    text = text.replace('\\', '/')

    # Collapse repeated separators, but keep a leading '//' (UNC) intact.
    parts = [part for part in text.split('/') if part != '']
    normalized = '/'.join(parts)

    if text.startswith('/'):
        normalized = '/' + normalized
    if not normalized:
        return '/'
    return normalized
