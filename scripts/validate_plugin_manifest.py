#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Validate a marguerite.harness/v1 plugin.json using only the stdlib.

Exit 0: valid. Exit 1: manifest/rule failure. Exit 2: CLI or manifest read failure.
--self-test runs six negative fixtures and the real stub in child processes.
"""

from __future__ import annotations

import argparse
import base64
import copy
import hashlib
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path, PurePosixPath, PureWindowsPath
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
STUB = ROOT / "examples" / "plugins" / "stub-hello"
SCHEMA = "marguerite.harness/v1"
SEMVER = re.compile(
    r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
    r"(?:-((?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?"
    r"(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$"
)
ID_RE = re.compile(r"^[a-z][a-z0-9-]{2,63}$")
TOOL_RE = re.compile(r"^[a-z][a-z0-9_]*(?:\.[a-z][a-z0-9_]*)+$")
DOMAIN_RE = re.compile(r"^(?=.{1,253}$)[A-Za-z0-9](?:[A-Za-z0-9.-]*[A-Za-z0-9])?$")
SECRET_REF_RE = re.compile(r"^[a-z][a-z0-9_]*$")
SHELL_EXECUTABLE_RE = re.compile(r"^[A-Za-z0-9._-]+$")
KINDS = {"tool", "skill", "provider", "sandbox", "memory", "ui", "interceptor", "metering"}
IDEMPOTENCY = {"read_only", "idempotent_write", "non_idempotent_write"}
METRICS = {"input_tokens", "output_tokens", "duration_ms", "calls"}
LAYERS = {"session", "runtime", "long_term"}
CONTROLS = {
    "form": ({"fields", "values"}, {"submit"}),
    "slider": ({"min", "max", "step", "value"}, {"change"}),
    "table": ({"columns", "rows"}, {"select"}),
    "preview": ({"text", "mime", "language"}, {"open"}),
    "diff": ({"before", "after", "file_path"}, {"save"}),
    "config_panel": ({"schema", "values"}, {"save"}),
}
TOP_LEVEL = {
    "schema_version", "id", "version", "kind", "description", "entry", "capabilities",
    "permissions_required", "min_kernel_version", "license", "author", "signature",
    "tools", "skills", "provider", "sandbox", "memory", "ui", "interceptor", "metering",
}
REQUIRED = {
    "schema_version", "id", "version", "kind", "entry", "capabilities",
    "permissions_required", "min_kernel_version", "license", "author", "signature",
}
CAP_FIELDS = {
    "fs.read": {"paths"}, "fs.write": {"paths"},
    "net.http": {"domains"}, "process.exec": {"commands"}, "model.invoke": {"models"},
    "memory.read": {"layers"}, "memory.write": {"layers"}, "ui.render": set(),
    "events.publish": {"topics"}, "events.subscribe": {"topics"},
    "metering.report": {"metrics"},
}

Errors = list[tuple[str, str, str]]


def fail(errors: Errors, rule: str, path: str, detail: str) -> None:
    errors.append((rule, path, detail))


def is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def nonempty_string(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def object_field(errors: Errors, value: Any, path: str) -> bool:
    if isinstance(value, dict):
        return True
    fail(errors, "FIELD_TYPE", path, "must be an object")
    return False


def string_list(errors: Errors, value: Any, path: str, *, empty: bool = False) -> list[str]:
    if not isinstance(value, list) or any(not nonempty_string(item) for item in value):
        fail(errors, "FIELD_TYPE", path, "must be an array of non-empty strings")
        return []
    if not empty and not value:
        fail(errors, "LIST_NONEMPTY", path, "must not be empty")
    return value


def exact_keys(errors: Errors, value: dict[str, Any], allowed: set[str], path: str, rule: str = "FIELD_UNKNOWN") -> None:
    for key in sorted(set(value) - allowed):
        fail(errors, rule, f"{path}.{key}", "field is not allowed")


def validate_entry(errors: Errors, entry: Any, manifest_path: Path) -> Path | None:
    if not object_field(errors, entry, "entry"):
        return None
    exact_keys(errors, entry, {"runtime", "path"}, "entry")
    runtime = entry.get("runtime")
    if runtime not in {"python3", "executable"}:
        fail(errors, "ENTRY_RUNTIME_INVALID", "entry.runtime", "must be python3 or executable")
    raw = entry.get("path")
    if not nonempty_string(raw):
        fail(errors, "ENTRY_PATH_INVALID", "entry.path", "must be a non-empty relative path")
        return None
    windows = PureWindowsPath(raw)
    posix = PurePosixPath(raw)
    if windows.drive or windows.is_absolute() or posix.is_absolute() or "\\" in raw:
        fail(errors, "ENTRY_PATH_INVALID", "entry.path", "absolute paths and backslashes are forbidden")
        return None
    if ".." in posix.parts or "." in posix.parts or not posix.parts:
        fail(errors, "ENTRY_PATH_INVALID", "entry.path", "path traversal is forbidden")
        return None
    if runtime == "python3" and posix.suffix != ".py":
        fail(errors, "ENTRY_RUNTIME_INVALID", "entry.path", "python3 entry must end in .py")
    candidate = manifest_path.parent.joinpath(*posix.parts)
    if not candidate.is_file():
        fail(errors, "ENTRY_NOT_FOUND", "entry.path", f"file does not exist: {candidate}")
        return None
    return candidate


def validate_scope_path(errors: Errors, raw: Any, path: str) -> None:
    if not nonempty_string(raw):
        fail(errors, "PATH_SCOPE_INVALID", path, "must be a non-empty string")
        return
    windows = PureWindowsPath(raw)
    if windows.drive or windows.is_absolute() or raw.startswith(("/", "\\")):
        fail(errors, "PATH_ROOT_OR_ABSOLUTE", path, "drive roots and all absolute paths are forbidden")
        return
    if "\\" in raw or "\x00" in raw:
        fail(errors, "PATH_SCOPE_INVALID", path, "use relative POSIX-style paths")
        return
    posix = PurePosixPath(raw)
    if ".." in posix.parts or not raw.startswith(("workspace/", "plugin-data/", "session/")):
        fail(errors, "PATH_SCOPE_INVALID", path, "only workspace/, plugin-data/ and session/ scopes are allowed")
        return
    if "*" in raw and not raw.endswith("/**"):
        fail(errors, "PATH_SCOPE_INVALID", path, "only a trailing /** wildcard is allowed")


def validate_domain(errors: Errors, domain: Any, path: str) -> None:
    if not nonempty_string(domain):
        fail(errors, "DOMAIN_INVALID", path, "must be a non-empty string")
        return
    if "*" in domain or "://" in domain or any(char in domain for char in "/:@[]"):
        fail(errors, "DOMAIN_INVALID", path, "use an explicit hostname without wildcard, scheme, port or path")
        return
    if not DOMAIN_RE.fullmatch(domain) or ".." in domain:
        fail(errors, "DOMAIN_INVALID", path, "invalid hostname")
        return
    for label in domain.split("."):
        if len(label) > 63 or label.startswith("-") or label.endswith("-"):
            fail(errors, "DOMAIN_INVALID", path, "invalid DNS label")
            return


def validate_capability(errors: Errors, capability: Any, index: int) -> str | None:
    path = f"capabilities[{index}]"
    if capability == "*" or (isinstance(capability, dict) and capability.get("type") == "*"):
        fail(errors, "CAPABILITY_WILDCARD", path, "wildcard capabilities are forbidden")
        return None
    if not object_field(errors, capability, path):
        return None
    cap_type = capability.get("type")
    if cap_type not in CAP_FIELDS:
        fail(errors, "CAPABILITY_TYPE_INVALID", f"{path}.type", f"unknown capability: {cap_type!r}")
        return None
    required = CAP_FIELDS[cap_type]
    exact_keys(errors, capability, {"type", *required}, path)
    for field in required:
        if field not in capability:
            fail(errors, "FIELD_REQUIRED", f"{path}.{field}", "field is required")
    if cap_type in {"fs.read", "fs.write"}:
        for item_index, raw in enumerate(string_list(errors, capability.get("paths"), f"{path}.paths")):
            validate_scope_path(errors, raw, f"{path}.paths[{item_index}]")
    elif cap_type == "net.http":
        for item_index, raw in enumerate(string_list(errors, capability.get("domains"), f"{path}.domains")):
            validate_domain(errors, raw, f"{path}.domains[{item_index}]")
    elif cap_type == "process.exec":
        commands = capability.get("commands")
        if not isinstance(commands, list) or not commands:
            fail(errors, "COMMAND_WHITELIST_EMPTY", f"{path}.commands", "must be a non-empty array")
        else:
            for command_index, command in enumerate(commands):
                command_path = f"{path}.commands[{command_index}]"
                if not object_field(errors, command, command_path):
                    continue
                exact_keys(errors, command, {"executable", "argv_prefix"}, command_path)
                executable = command.get("executable")
                if not nonempty_string(executable) or not SHELL_EXECUTABLE_RE.fullmatch(executable):
                    fail(errors, "COMMAND_INVALID", f"{command_path}.executable", "explicit executable name only")
                args = command.get("argv_prefix")
                if not isinstance(args, list) or any(not isinstance(arg, str) or "\x00" in arg for arg in args):
                    fail(errors, "COMMAND_INVALID", f"{command_path}.argv_prefix", "must be a string array without NUL")
    elif cap_type == "model.invoke":
        models = string_list(errors, capability.get("models"), f"{path}.models")
        for model_index, model in enumerate(models):
            if model.count("/") != 1 or any(not part for part in model.split("/")):
                fail(errors, "MODEL_INVALID", f"{path}.models[{model_index}]", "must be provider/model")
    elif cap_type in {"memory.read", "memory.write"}:
        layers = string_list(errors, capability.get("layers"), f"{path}.layers")
        if any(layer not in LAYERS for layer in layers):
            fail(errors, "MEMORY_LAYER_INVALID", f"{path}.layers", f"allowed: {sorted(LAYERS)}")
    elif cap_type in {"events.publish", "events.subscribe"}:
        topics = string_list(errors, capability.get("topics"), f"{path}.topics")
        if any("*" in topic for topic in topics):
            fail(errors, "EVENT_TOPIC_INVALID", f"{path}.topics", "wildcards are forbidden")
    elif cap_type == "metering.report":
        metrics = string_list(errors, capability.get("metrics"), f"{path}.metrics")
        if any(metric not in METRICS for metric in metrics):
            fail(errors, "METRIC_INVALID", f"{path}.metrics", "usage metrics only")
    return cap_type


def validate_tools(errors: Errors, tools: Any) -> set[str]:
    names: set[str] = set()
    if not isinstance(tools, list):
        fail(errors, "FIELD_TYPE", "tools", "must be an array")
        return names
    for index, tool in enumerate(tools):
        path = f"tools[{index}]"
        if not object_field(errors, tool, path):
            continue
        exact_keys(errors, tool, {"name", "description", "parameters", "returns", "timeout_ms", "idempotency", "idem_key"}, path)
        name = tool.get("name")
        if not isinstance(name, str) or not TOOL_RE.fullmatch(name):
            fail(errors, "TOOL_NAME_INVALID", f"{path}.name", "must be dotted snake_case")
        elif name in names:
            fail(errors, "TOOL_NAME_DUPLICATE", f"{path}.name", "duplicate tool name")
        else:
            names.add(name)
        if not nonempty_string(tool.get("description")):
            fail(errors, "FIELD_TYPE", f"{path}.description", "must be non-empty text")
        for field in ("parameters", "returns"):
            schema = tool.get(field)
            if not object_field(errors, schema, f"{path}.{field}"):
                continue
            if not isinstance(schema.get("type"), str):
                fail(errors, "JSON_SCHEMA_INVALID", f"{path}.{field}.type", "type is required")
            if field == "parameters" and (schema.get("type") != "object" or schema.get("additionalProperties") is not False):
                fail(errors, "JSON_SCHEMA_INVALID", f"{path}.parameters", "object with additionalProperties=false is required")
        if not is_int(tool.get("timeout_ms")) or not 1 <= tool["timeout_ms"] <= 300_000:
            fail(errors, "TIMEOUT_INVALID", f"{path}.timeout_ms", "must be an integer in 1..300000")
        if tool.get("idempotency") not in IDEMPOTENCY:
            fail(errors, "IDEMPOTENCY_INVALID", f"{path}.idempotency", f"allowed: {sorted(IDEMPOTENCY)}")
        if tool.get("idem_key") != "kernel.tool.v1":
            fail(errors, "IDEM_KEY_INVALID", f"{path}.idem_key", "must be kernel.tool.v1")
    return names


def validate_skills(errors: Errors, skills: Any) -> None:
    if not isinstance(skills, list):
        fail(errors, "FIELD_TYPE", "skills", "must be an array")
        return
    for index, skill in enumerate(skills):
        path = f"skills[{index}]"
        if not object_field(errors, skill, path):
            continue
        exact_keys(errors, skill, {"name", "description", "triggers", "input", "artifacts", "acceptance"}, path)
        for field in ("name", "description"):
            if not nonempty_string(skill.get(field)):
                fail(errors, "FIELD_TYPE", f"{path}.{field}", "must be non-empty text")
        string_list(errors, skill.get("triggers"), f"{path}.triggers")
        string_list(errors, skill.get("acceptance"), f"{path}.acceptance")
        schema = skill.get("input")
        if not isinstance(schema, dict) or schema.get("type") != "object":
            fail(errors, "JSON_SCHEMA_INVALID", f"{path}.input", "must be an object schema")
        artifacts = skill.get("artifacts")
        if not isinstance(artifacts, list):
            fail(errors, "FIELD_TYPE", f"{path}.artifacts", "must be an array")
            continue
        for artifact_index, artifact in enumerate(artifacts):
            artifact_path = f"{path}.artifacts[{artifact_index}]"
            if not object_field(errors, artifact, artifact_path):
                continue
            exact_keys(errors, artifact, {"path", "media_type", "required"}, artifact_path)
            validate_scope_path(errors, artifact.get("path"), f"{artifact_path}.path")
            if not nonempty_string(artifact.get("media_type")) or not isinstance(artifact.get("required"), bool):
                fail(errors, "FIELD_TYPE", artifact_path, "media_type and boolean required are mandatory")


def scan_ui_text(errors: Errors, value: Any, path: str) -> None:
    if isinstance(value, dict):
        for key, child in value.items():
            child_path = f"{path}.{key}"
            if re.fullmatch(r"(?i)on[a-z][a-z0-9_]*", key):
                fail(errors, "UI_INLINE_EVENT_FORBIDDEN", child_path, "inline event properties are forbidden")
            if key.lower() in {"html", "srcdoc", "script"}:
                fail(errors, "UI_PROPERTY_FORBIDDEN", child_path, "raw code properties are forbidden")
            scan_ui_text(errors, child, child_path)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            scan_ui_text(errors, child, f"{path}[{index}]")
    elif isinstance(value, str):
        lowered = value.lower()
        if "<script" in lowered:
            fail(errors, "UI_SCRIPT_FORBIDDEN", path, "script markup is forbidden")
        if "javascript:" in lowered:
            fail(errors, "UI_JAVASCRIPT_URL_FORBIDDEN", path, "javascript URLs are forbidden")
        if "<iframe" in lowered:
            fail(errors, "UI_IFRAME_FORBIDDEN", path, "iframe markup is forbidden")
        if re.search(r"(?i)<[^>]+\son[a-z][a-z0-9_]*\s*=", value):
            fail(errors, "UI_INLINE_EVENT_FORBIDDEN", path, "inline event markup is forbidden")


def validate_ui(errors: Errors, ui: Any, tool_names: set[str]) -> None:
    if not object_field(errors, ui, "ui"):
        return
    exact_keys(errors, ui, {"nodes"}, "ui", "UI_PROPERTY_FORBIDDEN")
    scan_ui_text(errors, ui, "ui")
    nodes = ui.get("nodes")
    if not isinstance(nodes, list):
        fail(errors, "UI_NODES_INVALID", "ui.nodes", "must be an array")
        return

    def visit(node: Any, path: str) -> None:
        if not object_field(errors, node, path):
            return
        exact_keys(errors, node, {"control", "id", "label", "props", "events", "children"}, path, "UI_PROPERTY_FORBIDDEN")
        control = node.get("control")
        if control not in CONTROLS:
            fail(errors, "UI_CONTROL_FORBIDDEN", f"{path}.control", f"allowed: {sorted(CONTROLS)}")
            return
        if not nonempty_string(node.get("id")):
            fail(errors, "UI_NODE_INVALID", f"{path}.id", "non-empty id is required")
        props = node.get("props", {})
        if isinstance(props, dict):
            allowed_props, allowed_events = CONTROLS[control]
            exact_keys(errors, props, allowed_props, f"{path}.props", "UI_PROPERTY_FORBIDDEN")
        else:
            fail(errors, "FIELD_TYPE", f"{path}.props", "must be an object")
            allowed_events = CONTROLS[control][1]
        events = node.get("events", [])
        if not isinstance(events, list):
            fail(errors, "FIELD_TYPE", f"{path}.events", "must be an array")
        else:
            for index, event in enumerate(events):
                event_path = f"{path}.events[{index}]"
                if not object_field(errors, event, event_path):
                    continue
                exact_keys(errors, event, {"type", "action"}, event_path, "UI_PROPERTY_FORBIDDEN")
                if event.get("type") not in allowed_events:
                    fail(errors, "UI_EVENT_FORBIDDEN", f"{path}.events[{index}].type", "event not allowed for control")
                action = event.get("action")
                if not isinstance(action, str) or not action.startswith("tool:") or action[5:] not in tool_names:
                    fail(errors, "UI_ACTION_INVALID", f"{path}.events[{index}].action", "must target a declared plugin tool")
        children = node.get("children", [])
        if not isinstance(children, list):
            fail(errors, "FIELD_TYPE", f"{path}.children", "must be an array")
        else:
            for index, child in enumerate(children):
                visit(child, f"{path}.children[{index}]")

    for index, node in enumerate(nodes):
        visit(node, f"ui.nodes[{index}]")


def validate_provider(errors: Errors, provider: Any) -> None:
    if not object_field(errors, provider, "provider"):
        return
    exact_keys(errors, provider, {"capabilities", "secret_refs"}, "provider")
    capabilities = provider.get("capabilities")
    if object_field(errors, capabilities, "provider.capabilities"):
        exact_keys(errors, capabilities, {"streaming", "tool_calling", "vision", "context_tokens"}, "provider.capabilities")
        for key in ("streaming", "tool_calling", "vision"):
            if not isinstance(capabilities.get(key), bool):
                fail(errors, "PROVIDER_CAPABILITY_INVALID", f"provider.capabilities.{key}", "must be boolean")
        if not is_int(capabilities.get("context_tokens")) or capabilities["context_tokens"] <= 0:
            fail(errors, "PROVIDER_CAPABILITY_INVALID", "provider.capabilities.context_tokens", "must be a positive integer")
    refs = provider.get("secret_refs")
    if not isinstance(refs, list) or any(not isinstance(ref, str) or not SECRET_REF_RE.fullmatch(ref) for ref in refs):
        fail(errors, "PROVIDER_SECRET_REF_INVALID", "provider.secret_refs", "logical snake_case names only")
    for forbidden in {"api_key", "apiKey", "secret", "token", "password"} & set(provider):
        fail(errors, "PROVIDER_SECRET_HARDCODED", f"provider.{forbidden}", "literal secret fields are forbidden")


def validate_kind_section(errors: Errors, manifest: dict[str, Any], tool_names: set[str]) -> None:
    kind = manifest.get("kind")
    if kind == "tool" and not manifest.get("tools"):
        fail(errors, "KIND_CONTRACT_REQUIRED", "tools", "kind=tool requires at least one tool")
    if kind == "skill" and not manifest.get("skills"):
        fail(errors, "KIND_CONTRACT_REQUIRED", "skills", "kind=skill requires at least one skill")
    for section in ("provider", "sandbox", "memory", "ui", "interceptor", "metering"):
        if kind == section and section not in manifest:
            fail(errors, "KIND_CONTRACT_REQUIRED", section, f"kind={kind} requires this object")
    if "provider" in manifest:
        validate_provider(errors, manifest["provider"])
    if "sandbox" in manifest:
        sandbox = manifest["sandbox"]
        if object_field(errors, sandbox, "sandbox"):
            exact_keys(errors, sandbox, {"features"}, "sandbox")
            features = sandbox.get("features")
            if object_field(errors, features, "sandbox.features"):
                exact_keys(errors, features, {"network", "write_disk", "snapshot"}, "sandbox.features")
                for key in ("network", "write_disk", "snapshot"):
                    if not isinstance(features.get(key), bool):
                        fail(errors, "SANDBOX_FEATURE_INVALID", f"sandbox.features.{key}", "must be boolean")
    if "memory" in manifest:
        memory = manifest["memory"]
        if object_field(errors, memory, "memory"):
            exact_keys(errors, memory, {"layers"}, "memory")
            layers = memory.get("layers")
            if object_field(errors, layers, "memory.layers"):
                exact_keys(errors, layers, LAYERS, "memory.layers")
                if not layers:
                    fail(errors, "MEMORY_LAYER_INVALID", "memory.layers", "at least one layer is required")
                for layer, access in layers.items():
                    if not isinstance(access, dict) or set(access) != {"read", "write"} or any(not isinstance(value, bool) for value in access.values()):
                        fail(errors, "MEMORY_LAYER_INVALID", f"memory.layers.{layer}", "requires boolean read and write")
    if "ui" in manifest:
        validate_ui(errors, manifest["ui"], tool_names)
    if "interceptor" in manifest:
        interceptor = manifest["interceptor"]
        if object_field(errors, interceptor, "interceptor"):
            exact_keys(errors, interceptor, {"hooks", "timeout_ms", "failure_policy"}, "interceptor")
            hooks = interceptor.get("hooks")
            if not isinstance(hooks, list) or not hooks or any(hook not in {"pre_tool_use", "post_tool_use"} for hook in hooks):
                fail(errors, "INTERCEPTOR_HOOK_INVALID", "interceptor.hooks", "known non-empty hook list required")
            if not is_int(interceptor.get("timeout_ms")) or not 1 <= interceptor["timeout_ms"] <= 300_000:
                fail(errors, "TIMEOUT_INVALID", "interceptor.timeout_ms", "must be in 1..300000")
            if interceptor.get("failure_policy") != "deny":
                fail(errors, "INTERCEPTOR_POLICY_INVALID", "interceptor.failure_policy", "v1 requires deny")
    if "metering" in manifest:
        metering = manifest["metering"]
        if object_field(errors, metering, "metering"):
            exact_keys(errors, metering, {"metrics"}, "metering")
            metrics = string_list(errors, metering.get("metrics"), "metering.metrics")
            if any(metric not in METRICS for metric in metrics):
                fail(errors, "METRIC_INVALID", "metering.metrics", "usage metrics only")


def validate_signature(errors: Errors, signature: Any, entry_path: Path | None) -> None:
    if signature is None:
        return
    if not object_field(errors, signature, "signature"):
        return
    exact_keys(errors, signature, {"algorithm", "key_id", "public_key", "entry_sha256", "value"}, "signature")
    if signature.get("algorithm") != "ed25519":
        fail(errors, "SIGNATURE_INVALID", "signature.algorithm", "must be ed25519")
    if not nonempty_string(signature.get("key_id")):
        fail(errors, "SIGNATURE_INVALID", "signature.key_id", "non-empty key id required")
    for field, size in (("public_key", 32), ("value", 64)):
        try:
            decoded = base64.b64decode(signature.get(field, ""), validate=True)
            if len(decoded) != size:
                raise ValueError("wrong decoded length")
        except (ValueError, TypeError):
            fail(errors, "SIGNATURE_INVALID", f"signature.{field}", f"must be Base64 for {size} bytes")
    digest = signature.get("entry_sha256")
    if not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest):
        fail(errors, "SIGNATURE_INVALID", "signature.entry_sha256", "64 lowercase hex characters required")
    elif entry_path is not None:
        actual = hashlib.sha256(entry_path.read_bytes()).hexdigest()
        if digest != actual:
            fail(errors, "SIGNATURE_ENTRY_HASH_MISMATCH", "signature.entry_sha256", "does not match entry bytes")


def validate_manifest(manifest: Any, manifest_path: Path) -> Errors:
    errors: Errors = []
    if not isinstance(manifest, dict):
        return [("SCHEMA_ROOT", "$", "manifest must be an object")]
    exact_keys(errors, manifest, TOP_LEVEL, "$")
    for field in sorted(REQUIRED - set(manifest)):
        fail(errors, "FIELD_REQUIRED", field, "field is required")
    if manifest.get("schema_version") != SCHEMA:
        fail(errors, "SCHEMA_VERSION_INVALID", "schema_version", f"must be {SCHEMA}")
    if not isinstance(manifest.get("id"), str) or not ID_RE.fullmatch(manifest.get("id", "")):
        fail(errors, "ID_INVALID", "id", "must match [a-z][a-z0-9-]{2,63}")
    for field, rule in (("version", "VERSION_INVALID"), ("min_kernel_version", "MIN_KERNEL_VERSION_INVALID")):
        if not isinstance(manifest.get(field), str) or not SEMVER.fullmatch(manifest.get(field, "")):
            fail(errors, rule, field, "strict SemVer is required")
    if manifest.get("kind") not in KINDS:
        fail(errors, "KIND_INVALID", "kind", f"allowed: {sorted(KINDS)}")
    if "description" in manifest and not nonempty_string(manifest["description"]):
        fail(errors, "FIELD_TYPE", "description", "must be non-empty text")
    for field in ("license", "author"):
        if not nonempty_string(manifest.get(field)):
            fail(errors, "FIELD_TYPE", field, "must be non-empty text")
    entry_path = validate_entry(errors, manifest.get("entry"), manifest_path) if "entry" in manifest else None

    declared: list[str] = []
    capabilities = manifest.get("capabilities")
    if "capabilities" in manifest:
        if not isinstance(capabilities, list):
            fail(errors, "FIELD_TYPE", "capabilities", "must be an array (empty is allowed)")
        else:
            for index, capability in enumerate(capabilities):
                cap_type = validate_capability(errors, capability, index)
                if cap_type is not None:
                    if cap_type in declared:
                        fail(errors, "CAPABILITY_DUPLICATE", f"capabilities[{index}].type", "duplicate capability type")
                    declared.append(cap_type)
    permissions = manifest.get("permissions_required")
    if "permissions_required" in manifest:
        if not isinstance(permissions, list) or any(not nonempty_string(item) for item in permissions):
            fail(errors, "FIELD_TYPE", "permissions_required", "must be a string array")
        elif "*" in permissions:
            fail(errors, "CAPABILITY_WILDCARD", "permissions_required", "wildcard permissions are forbidden")
        elif set(permissions) != set(declared) or len(permissions) != len(declared):
            fail(errors, "PERMISSION_CAPABILITY_MISMATCH", "permissions_required", "must exactly match declared capability types")
    tools = validate_tools(errors, manifest.get("tools", []))
    if "skills" in manifest:
        validate_skills(errors, manifest["skills"])
    validate_kind_section(errors, manifest, tools)
    if "signature" in manifest:
        validate_signature(errors, manifest["signature"], entry_path)
    return errors


def print_errors(errors: Errors) -> None:
    for rule, path, detail in errors:
        print(f"[FAIL] {rule} {path}: {detail}")
    print(f"PLUGIN_MANIFEST INVALID errors={len(errors)}")


def run_validator(path: Path) -> int:
    try:
        raw = path.read_bytes()
    except OSError as exc:
        print(f"[FAIL] MANIFEST_READ {path}: {exc}")
        return 2
    try:
        if raw.startswith(b"\xef\xbb\xbf"):
            raise ValueError("UTF-8 BOM is forbidden")
        manifest = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError, json.JSONDecodeError) as exc:
        print(f"[FAIL] MANIFEST_JSON {path}: {exc}")
        return 1
    errors = validate_manifest(manifest, path)
    if errors:
        print_errors(errors)
        return 1
    print(
        f"PLUGIN_MANIFEST VALID path={path} id={manifest['id']} "
        f"version={manifest['version']} capabilities={len(manifest['capabilities'])}"
    )
    return 0


def self_test() -> int:
    try:
        valid = json.loads((STUB / "plugin.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"[FAIL] SELF_TEST_STUB unreadable: {exc}")
        return 2
    cases = [
        ("missing_capabilities", "FIELD_REQUIRED"),
        ("wildcard_capability", "CAPABILITY_WILDCARD"),
        ("drive_root_write", "PATH_ROOT_OR_ABSOLUTE"),
        ("missing_entry_file", "ENTRY_NOT_FOUND"),
        ("inline_script_ui", "UI_SCRIPT_FORBIDDEN"),
        ("invalid_version", "VERSION_INVALID"),
    ]
    failed = 0
    with tempfile.TemporaryDirectory(prefix="marguerite-plugin-manifest-") as directory:
        base = Path(directory)
        (base / "echo.py").write_bytes((STUB / "echo.py").read_bytes())
        for name, expected_rule in cases:
            manifest = copy.deepcopy(valid)
            if name == "missing_capabilities":
                del manifest["capabilities"]
            elif name == "wildcard_capability":
                manifest["capabilities"] = ["*"]
            elif name == "drive_root_write":
                manifest["capabilities"] = [{"type": "fs.write", "paths": ["C:\\"]}]
                manifest["permissions_required"] = ["fs.write"]
            elif name == "missing_entry_file":
                manifest["entry"]["path"] = "does-not-exist.py"
            elif name == "inline_script_ui":
                manifest["ui"] = {"nodes": [{"control": "preview", "id": "bad", "props": {"text": "<script>alert(1)</script>"}}]}
            elif name == "invalid_version":
                manifest["version"] = "1.0"
            path = base / f"{name}.plugin.json"
            path.write_text(json.dumps(manifest, ensure_ascii=False), encoding="utf-8")
            result = subprocess.run(
                [sys.executable, str(Path(__file__).resolve()), str(path)],
                capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
            )
            output = (result.stdout + result.stderr).strip()
            for line in output.splitlines():
                print(f"  | {line}")
            passed = result.returncode == 1 and expected_rule in output
            print(
                f"[{'PASS' if passed else 'FAIL'}] NEGATIVE case={name} "
                f"expected_exit=1 actual_exit={result.returncode} rule={expected_rule} rule_hit={expected_rule in output}"
            )
            failed += 0 if passed else 1
    result = subprocess.run(
        [sys.executable, str(Path(__file__).resolve()), str(STUB / "plugin.json")],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
    )
    output = (result.stdout + result.stderr).strip()
    for line in output.splitlines():
        print(f"  | {line}")
    passed = result.returncode == 0 and "PLUGIN_MANIFEST VALID" in output
    print(
        f"[{'PASS' if passed else 'FAIL'}] VALID case=stub-hello "
        f"expected_exit=0 actual_exit={result.returncode}"
    )
    failed += 0 if passed else 1
    print(f"PLUGIN_MANIFEST_SELF_TEST {'PASS' if failed == 0 else 'FAIL'} negative=6 valid=1 failures={failed}")
    return 0 if failed == 0 else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", nargs="?", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test == (args.manifest is not None):
        parser.error("provide exactly one manifest path or --self-test")
    return self_test() if args.self_test else run_validator(args.manifest)


if __name__ == "__main__":
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except (OSError, ValueError):
        pass
    sys.exit(main())
