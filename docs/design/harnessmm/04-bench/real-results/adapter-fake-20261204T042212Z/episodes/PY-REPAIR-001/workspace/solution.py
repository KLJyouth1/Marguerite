def normalize_workspace_path(value):
    value = value.strip().replace('\\', '/')
    return value or '.'
