#!/usr/bin/env python3
"""Cross-surface brand colour single-source guard.

Brand semantic colours are defined once in brand/spec/surface-tokens.json
(authoritative hexes come from brand/spec/palette.json) and expressed per
surface: the Vue console (webui/src), the public website (website) and the
Android app (mobile/android/src). This guard asserts that a brand semantic
colour never appears as anything but its authoritative value.

Two detectors:

  1. BINDING — a declaration of a registered role name (CSS custom property
     or Compose `val`) must resolve to the authoritative hex. Derived values
     (var() / color-mix() without a literal) are accepted; a literal that is
     not the authority is a failure.

  2. STRIKE CLAIM — LOGO.md rule 2 reserves orange for the strike. Any
     saturated orange inside the strike hue band that is not the
     authoritative strike is a second orange claiming the same role, so it
     fails even when it sits on a theme-local token name.

Boundary (what this guard does NOT cover, deliberately):
  - Near-neutral roles (ink / paper / petal) and the blue roles are only
    value-checked where a role name is bound. Their drift is not detected
    heuristically: theme grounds and theme blues are a legitimate theme axis
    (webui/src/themes/differentiation.json), and a lightness/hue band around
    them would flag hundreds of intentional shades.
  - Roles with pinned=false (ok / warn / danger) have no authority in
    palette.json, so no value is asserted. They are reported as UNPINNED.
  - A role name that no surface declares is reported as UNBOUND, not failed:
    phase 1 pins values, adding the missing tokens is a later migration.
  - Only the scan roots listed in the spec are read; webui/public,
    pyengine/ and workbench/ are out of scope.

Usage:
  python scripts/check-cross-surface-brand.py            # scan the repo
  python scripts/check-cross-surface-brand.py --self-test # fixture两侧读数
  python scripts/check-cross-surface-brand.py --root <dir> [--surface <id>]
"""

import argparse
import json
import os
import re
import sys

# Windows consoles are cp936: without this, Chinese reason text lands as GBK
# when the output is redirected. Conclusion lines below stay ASCII regardless.
sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_SPEC = os.path.join(REPO_ROOT, "brand", "spec", "surface-tokens.json")
DEFAULT_PALETTE = os.path.join(REPO_ROOT, "brand", "spec", "palette.json")
DEFAULT_BASELINE = os.path.join(REPO_ROOT, "brand", "spec", "visual-baseline.json")
FIXTURE_ROOT = os.path.join(REPO_ROOT, "scripts", "fixtures", "cross-surface-brand")

REQUIRED_ROLES = [
    "brand", "strike", "ink", "paper", "petal",
    "blue", "blue-bright", "ok", "warn", "danger",
]

SCAN_EXTENSIONS = {
    ".css", ".html", ".vue", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs",
    ".kt", ".svg", ".json", ".webmanifest", ".xml",
}
SKIP_DIRS = {
    "node_modules", "dist", "build", "out", "target", "coverage",
    ".git", ".next", ".nuxt", ".venv", "__pycache__",
}

# #rgb / #rgba / #rrggbb / #rrggbbaa (alpha ignored). The lookbehind keeps
# HTML entities (&#8593;) out; url(#id) references are stripped before matching.
HEX_RE = re.compile(r"(?<![&\w])#([0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b")
RGB_RE = re.compile(r"rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})[^)]*\)?")
KOTLIN_HEX_RE = re.compile(r"\b0x([0-9a-fA-F]{8})\b")
URL_REF_RE = re.compile(r"url\(\s*#[\w-]+\s*\)")

LINE_COMMENT_EXTS = {".kt", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".vue"}
HTML_COMMENT_EXTS = {".html", ".vue", ".svg", ".xml"}

# The strike-claim band, anchored on #F56600 (hue ~25 deg, s ~1.0, l ~0.48).
# The upper hue bound stops before the warn ambers (#E8B23A / #FBBF24, hue
# 41-43 deg) and the saturation floor keeps warm browns / taupes / sands
# (#8A4F26, #E2B07A, …) out: they are neutral-ish theme colours, not a second
# accent claiming the strike role.
STRIKE_BAND_HUE = (14.0, 32.0)
STRIKE_BAND_SAT_MIN = 0.7
STRIKE_BAND_LIGHT = (0.18, 0.72)


def hex_to_rgb(digits):
    if len(digits) in (3, 4):
        digits = "".join(c * 2 for c in digits)
    return (int(digits[0:2], 16), int(digits[2:4], 16), int(digits[4:6], 16))


def rgb_to_hex(rgb):
    return "#%02X%02X%02X" % rgb


def hsl(rgb):
    r, g, b = (c / 255.0 for c in rgb)
    mx, mn = max(r, g, b), min(r, g, b)
    light = (mx + mn) / 2.0
    delta = mx - mn
    if delta == 0:
        return 0.0, 0.0, light
    sat = delta / (1.0 - abs(2.0 * light - 1.0))
    if mx == r:
        hue = ((g - b) / delta) % 6
    elif mx == g:
        hue = (b - r) / delta + 2
    else:
        hue = (r - g) / delta + 4
    return (hue * 60.0) % 360.0, sat, light


def in_strike_band(rgb):
    hue, sat, light = hsl(rgb)
    return (
        STRIKE_BAND_HUE[0] <= hue <= STRIKE_BAND_HUE[1]
        and sat >= STRIKE_BAND_SAT_MIN
        and STRIKE_BAND_LIGHT[0] <= light <= STRIKE_BAND_LIGHT[1]
    )


def strip_comments(text, ext):
    """Blank out comments while preserving line numbering."""

    def blank(match):
        return re.sub(r"[^\n]", " ", match.group(0))

    text = re.sub(r"/\*.*?\*/", blank, text, flags=re.S)
    if ext in HTML_COMMENT_EXTS:
        text = re.sub(r"<!--.*?-->", blank, text, flags=re.S)
    if ext in LINE_COMMENT_EXTS:
        # Keep the char before `//` and never eat `://` (URLs).
        text = re.sub(r"(^|[^:])//[^\n]*", lambda m: m.group(1), text)
    return text


def literals_in(line, ext):
    out = []
    line = URL_REF_RE.sub("", line)
    for m in HEX_RE.finditer(line):
        out.append((m.group(0), hex_to_rgb(m.group(1))))
    for m in RGB_RE.finditer(line):
        out.append((m.group(0), (int(m.group(1)), int(m.group(2)), int(m.group(3)))))
    if ext == ".kt":
        for m in KOTLIN_HEX_RE.finditer(line):
            digits = m.group(1)
            out.append((m.group(0), hex_to_rgb(digits[2:8])))
    return out


def literals_with_offsets(line, ext):
    """Same literals as literals_in(), but with (start, end) so a detector can
    ask WHICH declaration owns a colour. url(#id) is blanked in place (not
    removed) so offsets stay aligned with the original line."""
    out = []
    blanked = URL_REF_RE.sub(lambda m: " " * len(m.group(0)), line)
    for m in HEX_RE.finditer(blanked):
        out.append((m.group(0), hex_to_rgb(m.group(1)), m.start(), m.end()))
    for m in RGB_RE.finditer(blanked):
        out.append((m.group(0), (int(m.group(1)), int(m.group(2)), int(m.group(3))), m.start(), m.end()))
    if ext == ".kt":
        for m in KOTLIN_HEX_RE.finditer(blanked):
            digits = m.group(1)
            out.append((m.group(0), hex_to_rgb(digits[2:8]), m.start(), m.end()))
    return out


# A declaration that can own a colour literal. CSS custom properties cover
# .css/.vue/.html/.svg; Compose `val Name = Color(0xAARRGGBB)` covers .kt.
CSS_DECL_RE = re.compile(r"(--[\w-]+)\s*:\s*([^;{}]*)")
KOTLIN_DECL_RE = re.compile(r"\bval\s+([A-Za-z_][\w]*)\s*=\s*Color\(\s*0x[0-9a-fA-F]{8}\s*\)")


def declaration_owning(line, ext, offset):
    """(name, span) of the declaration containing `offset`, or None."""
    pattern = KOTLIN_DECL_RE if ext == ".kt" else CSS_DECL_RE
    for m in pattern.finditer(line):
        if m.start() <= offset < m.end():
            return m.group(1)
    return None


def iter_files(root):
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
        for name in sorted(filenames):
            if os.path.splitext(name)[1].lower() in SCAN_EXTENSIONS:
                yield os.path.join(dirpath, name)


def load_json(path, label):
    try:
        with open(path, "r", encoding="utf-8") as fh:
            return json.load(fh)
    except FileNotFoundError:
        raise SystemExit("CROSS_SURFACE_BRAND: FAIL %s not found: %s" % (label, path))
    except json.JSONDecodeError as exc:
        raise SystemExit("CROSS_SURFACE_BRAND: FAIL %s is not valid JSON: %s (%s)" % (label, path, exc))


def document_palette_entries(palette):
    """palette.json#documentPalette, structurally validated.

    The document palette (business-plan.pdf) is NOT a brand palette: the six
    brand colours stay untouched and LOGO.md's orange reservation still applies.
    Every entry must therefore carry `source` (which PDF role it came from) and
    `scope`, otherwise the colour is an unregistered hex wearing a registry's
    clothes. Returns ({HEX: entry}, problems).
    """

    problems = []
    out = {}
    block = palette.get("documentPalette")
    if block is None:
        return out, problems
    if not isinstance(block, dict) or not isinstance(block.get("entries"), list):
        problems.append("palette documentPalette must be an object with an `entries` array")
        return out, problems
    for index, entry in enumerate(block["entries"], 1):
        if not isinstance(entry, dict):
            problems.append("documentPalette entry #%d is not an object" % index)
            continue
        hex_value = str(entry.get("hex") or "").upper()
        if not re.fullmatch(r"#[0-9A-F]{6}", hex_value):
            problems.append("documentPalette entry #%d has no valid 6-digit hex: %r" % (index, entry.get("hex")))
            continue
        for field in ("name", "role", "source", "scope"):
            if not str(entry.get(field) or "").strip():
                problems.append(
                    "documentPalette entry %s (%s) is missing `%s` — an unregistered source is a second palette"
                    % (entry.get("name"), hex_value, field)
                )
        if hex_value in out:
            problems.append("documentPalette hex %s is declared twice" % hex_value)
        out[hex_value] = entry
    return out, problems


def validate_spec(spec, palette, spec_path, palette_path):
    """Structural + authority checks. Returns a list of ASCII failure lines."""
    problems = []
    palette_by_hex = {}
    for entry in palette.get("colors", []):
        palette_by_hex[str(entry.get("hex", "")).upper()] = entry.get("name")
    document_by_hex, document_problems = document_palette_entries(palette)
    problems.extend(document_problems)
    roles = {r.get("role"): r for r in spec.get("roles", [])}
    for required in REQUIRED_ROLES:
        if required not in roles:
            problems.append("spec is missing required role: %s" % required)
    used_document_hexes = set()
    for role_name, role in roles.items():
        names = role.get("names") or {}
        for surface in spec.get("surfaces", []):
            if not names.get(surface["id"]):
                problems.append("spec role %s has no name for surface %s" % (role_name, surface["id"]))
        if not role.get("pinned"):
            if role.get("hex") is not None:
                problems.append("spec role %s is unpinned but carries a hex" % role_name)
            continue
        hex_value = str(role.get("hex") or "").upper()
        if hex_value in document_by_hex:
            used_document_hexes.add(hex_value)
            for field in ("source", "scope"):
                if not str(role.get(field) or "").strip():
                    problems.append(
                        "spec role %s is pinned to a documentPalette hex but carries no `%s`" % (role_name, field)
                    )
            expected_name = role.get("paletteName")
            actual_name = document_by_hex[hex_value].get("name")
            if expected_name and expected_name != actual_name:
                problems.append(
                    "spec role %s paletteName %r does not match documentPalette entry %r for %s"
                    % (role_name, expected_name, actual_name, hex_value)
                )
            continue
        if hex_value not in palette_by_hex:
            problems.append(
                "spec role %s hex %s is not in %s — authoritative values come from the palette only"
                % (role_name, role.get("hex"), os.path.relpath(palette_path, REPO_ROOT).replace("\\", "/"))
            )
            continue
        expected_name = role.get("paletteName")
        if expected_name and palette_by_hex[hex_value] != expected_name:
            problems.append(
                "spec role %s paletteName %r does not match palette entry %r for %s"
                % (role_name, expected_name, palette_by_hex[hex_value], hex_value)
            )
    for hex_value, entry in sorted(document_by_hex.items()):
        if hex_value not in used_document_hexes:
            problems.append(
                "documentPalette entry %s (%s) is bound by no pinned role — a colour nobody names is a second palette"
                % (entry.get("name"), hex_value)
            )
    return problems


BASELINE_TOKEN_RE = re.compile(r"(--[\w-]+)\s*:\s*([^;{}]+)")
RULE_HEADER_RE = re.compile(r"([^{}]*)\{")


def _norm_value(value):
    return re.sub(r"\s+", "", str(value or "")).upper()


def parse_token_declarations(path):
    """(comment-stripped text, {custom property: raw value}) of a stylesheet."""
    ext = os.path.splitext(path)[1].lower()
    with open(path, "r", encoding="utf-8", errors="replace") as fh:
        text = strip_comments(fh.read(), ext)
    declared = {}
    for m in BASELINE_TOKEN_RE.finditer(text):
        declared[m.group(1)] = m.group(2).strip()
    return text, declared


def validate_visual_baseline(root, registry_path, palette, spec):
    """brand/spec/visual-baseline.json must behave as a single source.

    Judgements (each one is a real failure, not a warning):
      * the registry itself is missing / malformed  -> the guard would otherwise
        silently stop checking anything;
      * every registered token (type scale / spacing / page / table / emitted
        document colour) is defined in EVERY registered token file with exactly
        the registered value  -> webui and website cannot drift apart;
      * a token file may not declare an unregistered --vb-* token, nor a colour
        registered with emit:false  -> the token layer cannot become a dumping
        ground for invented values;
      * a definition-only token file may not carry rule headers;
      * every web-increment entry must point at a file that really defines it.
    """
    problems = []
    try:
        with open(registry_path, "r", encoding="utf-8") as fh:
            registry = json.load(fh)
    except FileNotFoundError:
        return [
            "visual baseline registry not found: %s (a missing registry must never silently disable this guard)"
            % registry_path
        ]
    except json.JSONDecodeError as exc:
        return ["visual baseline registry is not valid JSON: %s (%s)" % (registry_path, exc)]
    if not isinstance(registry, dict):
        return ["visual baseline registry must be a JSON object: %s" % registry_path]

    expected = {}
    blocked = set()
    for group in ("neutrals", "typeScale", "spacing", "page", "table"):
        block = registry.get(group)
        if not isinstance(block, dict) or not isinstance(block.get("entries"), list) or not block["entries"]:
            problems.append("visual baseline `%s` must be an object with a non-empty `entries` array" % group)
            continue
        if not str(block.get("source") or "").strip():
            problems.append("visual baseline `%s` has no `source`" % group)
        for index, entry in enumerate(block["entries"], 1):
            if not isinstance(entry, dict):
                problems.append("visual baseline %s entry #%d is not an object" % (group, index))
                continue
            token = str(entry.get("token") or "")
            value = entry.get("css")
            if not token.startswith("--vb-"):
                problems.append("visual baseline %s entry #%d token %r must start with --vb-" % (group, index, token))
                continue
            if not str(value or "").strip():
                problems.append("visual baseline %s token %s has no `css` value" % (group, token))
                continue
            if not str(entry.get("purpose") or "").strip():
                problems.append("visual baseline %s token %s has no `purpose`" % (group, token))
            if token in expected:
                problems.append("visual baseline token %s is declared twice" % token)
            expected[token] = _norm_value(value)

    document_by_hex, _ = document_palette_entries(palette)
    for role in spec.get("roles", []):
        if not role.get("pinned"):
            continue
        hex_value = str(role.get("hex") or "").upper()
        if hex_value not in document_by_hex:
            continue
        for name in (role.get("names") or {}).values():
            if not name or not name.startswith("--"):
                continue
            if role.get("emit") is False:
                blocked.add(name)
            else:
                expected[name] = _norm_value(hex_value)

    token_files = registry.get("tokenFiles")
    if not isinstance(token_files, list) or not token_files:
        problems.append("visual baseline `tokenFiles` must be a non-empty array")
        token_files = []
    file_rels = []
    declared_in = {}
    for index, entry in enumerate(token_files, 1):
        if not isinstance(entry, dict) or not str(entry.get("path") or "").strip():
            problems.append("visual baseline tokenFiles #%d must be an object with a `path`" % index)
            continue
        rel = str(entry["path"])
        file_rels.append(rel)
        path = os.path.join(root, rel.replace("/", os.sep))
        if not os.path.isfile(path):
            problems.append("visual baseline token file not found: %s" % rel)
            continue
        text, declared = parse_token_declarations(path)
        if entry.get("definitionOnly"):
            for header in RULE_HEADER_RE.findall(text):
                if header.strip() != ":root":
                    problems.append(
                        "%s is registered as definition-only but carries a rule header %r"
                        % (rel, header.strip()[:60])
                    )
        for name, value in declared.items():
            if not name.startswith("--vb-"):
                continue
            if name in blocked:
                problems.append(
                    "%s declares %s, which is registered with emit:false (LOGO.md orange reservation / danger spectrum)"
                    % (rel, name)
                )
                continue
            if name not in expected:
                problems.append("%s declares %s, which is not registered in brand/spec/visual-baseline.json" % (rel, name))
                continue
            if _norm_value(value) != expected[name]:
                problems.append("%s: %s is %s but the registry says %s" % (rel, name, value.strip(), expected[name]))
            declared_in.setdefault(name, set()).add(rel)
    for name in sorted(expected):
        present = declared_in.get(name, set())
        for rel in file_rels:
            if rel not in present:
                problems.append(
                    "registered token %s is missing from %s (every registered surface must carry the same baseline)"
                    % (name, rel)
                )

    increments = registry.get("webIncrements")
    if not isinstance(increments, dict):
        problems.append("visual baseline `webIncrements` must be an object")
    else:
        for group in ("radius", "shadow", "gradient", "icon"):
            block = increments.get(group)
            if not isinstance(block, dict):
                problems.append("visual baseline webIncrements is missing `%s`" % group)
                continue
            for field in ("source", "purpose"):
                if not str(block.get(field) or "").strip():
                    problems.append("webIncrements.%s has no `%s`" % (group, field))
            tokens = block.get("tokens") or []
            if not isinstance(tokens, list):
                problems.append("webIncrements.%s.tokens must be an array" % group)
                tokens = []
            if not tokens and not str(block.get("rule") or "").strip():
                problems.append("webIncrements.%s has neither `tokens` nor a `rule`" % group)
            for index, token in enumerate(tokens, 1):
                if not isinstance(token, dict):
                    problems.append("webIncrements.%s token #%d is not an object" % (group, index))
                    continue
                name = str(token.get("name") or "")
                defined_in_path = str(token.get("definedIn") or "")
                if not name.startswith("--") or not defined_in_path:
                    problems.append("webIncrements.%s token #%d needs `name` (--*) and `definedIn`" % (group, index))
                    continue
                if not str(token.get("purpose") or "").strip():
                    problems.append("webIncrements.%s token %s has no `purpose`" % (group, name))
                path = os.path.join(root, defined_in_path.replace("/", os.sep))
                if not os.path.isfile(path):
                    problems.append("webIncrements.%s token %s points at a missing file: %s" % (group, name, defined_in_path))
                    continue
                _text, declared = parse_token_declarations(path)
                if name not in declared:
                    problems.append("webIncrements.%s token %s is not defined in %s" % (group, name, defined_in_path))
            for asset in block.get("assets") or []:
                if not os.path.exists(os.path.join(root, str(asset).replace("/", os.sep))):
                    problems.append("webIncrements.%s asset not found: %s" % (group, asset))
    return problems


class Scanner:
    def __init__(self, spec, palette):
        self.spec = spec
        self.palette = palette
        self.findings = []
        self.info = []
        self.stats = {"files": 0, "literals": 0, "bindings": 0}
        self.seen_bindings = set()
        self._seen_findings = set()
        self.strike_rgb = None
        for role in spec.get("roles", []):
            if role.get("role") == "strike" and role.get("pinned"):
                self.strike_rgb = hex_to_rgb(str(role["hex"]).lstrip("#"))
        # Document palette (business-plan.pdf): the hexes themselves and the
        # registered token name -> value map used by the doc-hex detector.
        self.doc_hexes = set()
        self.doc_token_rgb = {}
        document_by_hex, _ = document_palette_entries(palette)
        for hex_value in document_by_hex:
            self.doc_hexes.add(hex_to_rgb(hex_value.lstrip("#")))
        for role in spec.get("roles", []):
            if not role.get("pinned"):
                continue
            hex_value = str(role.get("hex") or "").upper()
            if hex_value not in document_by_hex:
                continue
            rgb = hex_to_rgb(hex_value.lstrip("#"))
            for name in (role.get("names") or {}).values():
                if name:
                    self.doc_token_rgb[name] = rgb

    def role_bindings(self, kind, surface_ids):
        """[(role, name, authority_rgb, authority_hex)] for this surface kind."""
        out = []
        for role in self.spec.get("roles", []):
            if not role.get("pinned"):
                continue
            names = role.get("names") or {}
            for surface_id in surface_ids:
                name = names.get(surface_id)
                if not name:
                    continue
                if kind == "compose" and not name[:1].isupper():
                    continue
                if kind == "css" and not name.startswith("--"):
                    continue
                out.append((role["role"], name, hex_to_rgb(str(role["hex"]).lstrip("#")), str(role["hex"]).upper()))
        return out

    def add_finding(self, kind, surface, relpath, line_no, detail):
        key = (kind, surface, relpath, line_no, detail)
        if key in self._seen_findings:
            return
        self._seen_findings.add(key)
        self.findings.append("FAIL %s %s:%d %s" % (surface, relpath, line_no, detail))

    def patterns_for(self, kind, surface_ids):
        """[(kind, role, name, authority_rgb, authority_hex, pattern)] for one kind."""
        bindings = self.role_bindings(kind, surface_ids)
        if kind == "compose":
            return [
                (kind, role, name, authority_rgb, authority_hex,
                 re.compile(r"\bval\s+" + re.escape(name) + r"\s*=\s*Color\(\s*0x([0-9a-fA-F]{8})\s*\)"))
                for role, name, authority_rgb, authority_hex in bindings
            ]
        return [
            (kind, role, name, authority_rgb, authority_hex,
             re.compile(r"(?<![\w-])" + re.escape(name) + r"['\"]?\s*:\s*([^;{}\n]*)"))
            for role, name, authority_rgb, authority_hex in bindings
        ]

    def scan_root(self, surface_label, root, groups, display_root=None):
        """groups: [(kind, [surface_ids])] — every group's patterns apply to every line."""
        patterns = []
        for kind, surface_ids in groups:
            patterns.extend(self.patterns_for(kind, surface_ids))
        base = display_root or root
        for path in iter_files(root):
            ext = os.path.splitext(path)[1].lower()
            try:
                with open(path, "r", encoding="utf-8", errors="replace") as fh:
                    raw = fh.read()
            except OSError as exc:
                self.add_finding("io", surface_label, os.path.relpath(path, base).replace("\\", "/"), 0,
                                 "unreadable file (%s)" % exc)
                continue
            self.stats["files"] += 1
            relpath = os.path.relpath(path, base).replace("\\", "/")
            lines = strip_comments(raw, ext).split("\n")
            for index, line in enumerate(lines, 1):
                literals = literals_in(line, ext)
                self.stats["literals"] += len(literals)
                for raw_literal, rgb in literals:
                    if self.strike_rgb is not None and rgb != self.strike_rgb and in_strike_band(rgb):
                        self.add_finding(
                            "strike-claim", surface_label, relpath, index,
                            "second orange %s (rgb %d,%d,%d) claims the strike role; authoritative strike is %s"
                            % (raw_literal, rgb[0], rgb[1], rgb[2], rgb_to_hex(self.strike_rgb)),
                        )
                # Document colours may only appear as a registered token
                # definition. Bare use, an unregistered variable name, or a value
                # that drifts from the registry are three separate failures.
                for raw_literal, rgb, start, _end in literals_with_offsets(line, ext):
                    if rgb not in self.doc_hexes:
                        continue
                    owner = declaration_owning(line, ext, start)
                    if owner is None:
                        self.add_finding(
                            "doc-hex-bare", surface_label, relpath, index,
                            "document colour %s used outside a registered token definition; document colours "
                            "may only appear as `--<registered token>: <hex>` (brand/spec/visual-baseline.json)"
                            % raw_literal,
                        )
                        continue
                    expected = self.doc_token_rgb.get(owner)
                    if expected is None:
                        self.add_finding(
                            "doc-hex-unregistered", surface_label, relpath, index,
                            "document colour %s is bound to %s, which is not a registered document token "
                            "(brand/spec/surface-tokens.json)" % (raw_literal, owner),
                        )
                    elif expected != rgb:
                        self.add_finding(
                            "doc-hex-drift", surface_label, relpath, index,
                            "document token %s is bound to %s; the registered value is %s"
                            % (owner, raw_literal, rgb_to_hex(expected)),
                        )
                for kind, role, name, authority_rgb, authority_hex, pattern in patterns:
                    for match in pattern.finditer(line):
                        self.stats["bindings"] += 1
                        self.seen_bindings.add((surface_label, role, name))
                        if kind == "compose":
                            found = [("0x" + match.group(1), hex_to_rgb(match.group(1)[2:8]))]
                        else:
                            found = literals_in(match.group(1), ext)
                        for raw_literal, rgb in found:
                            if rgb != authority_rgb:
                                self.add_finding(
                                    "binding", surface_label, relpath, index,
                                    "role %s bound as %s to %s (rgb %d,%d,%d); authoritative value is %s"
                                    % (role, name, raw_literal, rgb[0], rgb[1], rgb[2], authority_hex),
                                )

    def report_unbound(self, surfaces):
        for surface in surfaces:
            kind = surface["kind"]
            for role, name, _rgb, _hex in self.role_bindings(kind, [surface["id"]]):
                if (surface["id"], role, name) not in self.seen_bindings:
                    self.info.append("INFO unbound surface=%s role=%s name=%s" % (surface["id"], role, name))


def run_scan(spec, palette, surfaces, root_override=None, surface_override=None):
    scanner = Scanner(spec, palette)
    if root_override:
        if not os.path.isdir(root_override):
            scanner.findings.append("FAIL scan root not found: %s" % root_override)
            return scanner
        by_id = {s["id"]: s for s in surfaces}
        if surface_override:
            if surface_override not in by_id:
                scanner.findings.append("FAIL unknown --surface %s" % surface_override)
                return scanner
            scanner.scan_root(surface_override, root_override,
                              [(by_id[surface_override]["kind"], [surface_override])],
                              display_root=root_override)
        else:
            # Inferred: every registered name of every surface kind is applied,
            # so a fixture does not have to declare which surface it imitates.
            groups = [(s["kind"], [s["id"]]) for s in surfaces]
            scanner.scan_root("fixture", root_override, groups, display_root=root_override)
        return scanner

    for surface in surfaces:
        root = os.path.join(REPO_ROOT, surface["root"].replace("/", os.sep))
        if not os.path.isdir(root):
            scanner.findings.append(
                "FAIL surface=%s scan root not found: %s (a missing root must never silently disable this guard)"
                % (surface["id"], surface["root"])
            )
            continue
        scanner.scan_root(surface["id"], root, [(surface["kind"], [surface["id"]])])
    scanner.report_unbound(surfaces)
    return scanner


def emit(scanner, spec):
    for line in scanner.findings:
        print(line)
    for line in scanner.info:
        print(line)
    for role in spec.get("roles", []):
        if not role.get("pinned"):
            print("INFO unpinned role=%s (no authority in brand/spec/palette.json; value not checked)" % role["role"])
    verdict = "FAIL" if scanner.findings else "PASS"
    print(
        "CROSS_SURFACE_BRAND: %s findings=%d scanned_files=%d literals=%d bindings=%d unbound=%d unpinned_roles=%d"
        % (
            verdict,
            len(scanner.findings),
            scanner.stats["files"],
            scanner.stats["literals"],
            scanner.stats["bindings"],
            len(scanner.info),
            sum(1 for r in spec.get("roles", []) if not r.get("pinned")),
        )
    )
    return 1 if scanner.findings else 0


SELFTEST_CASES = [
    ("pass-css", 0),
    ("pass-compose", 0),
    ("fail-strike-drift", 1),
    ("fail-binding", 1),
    ("pass-doc-token", 0),
    ("fail-doc-hex-bare", 1),
    ("fail-doc-hex-unregistered", 1),
    ("fail-doc-hex-drift", 1),
]


def baseline_self_test(spec, palette, registry_path):
    """Counterexamples for validate_visual_baseline(): the registry judgement
    must go red on a drifted value, an unregistered token, a missing token, an
    emit:false leak and a broken web-increment pointer — and stay green on the
    untouched copy. Nothing here writes to the repository."""
    import shutil
    import tempfile

    cases = []

    def materialize(root):
        with open(registry_path, "r", encoding="utf-8") as fh:
            registry = json.load(fh)
        rels = ["brand/spec/visual-baseline.json", "brand/spec/palette.json", "brand/spec/surface-tokens.json"]
        for entry in registry.get("tokenFiles", []):
            if isinstance(entry, dict) and entry.get("path"):
                rels.append(str(entry["path"]))
        for block in (registry.get("webIncrements") or {}).values():
            if not isinstance(block, dict):
                continue
            for token in block.get("tokens") or []:
                if isinstance(token, dict) and token.get("definedIn"):
                    rels.append(str(token["definedIn"]))
            for asset in block.get("assets") or []:
                rels.append(str(asset))
        for rel in sorted(set(rels)):
            src = os.path.join(REPO_ROOT, rel.replace("/", os.sep))
            dst = os.path.join(root, rel.replace("/", os.sep))
            if os.path.isdir(src):
                shutil.copytree(src, dst, dirs_exist_ok=True)
            elif os.path.isfile(src):
                os.makedirs(os.path.dirname(dst), exist_ok=True)
                shutil.copyfile(src, dst)
        return os.path.join(root, "brand", "spec", "visual-baseline.json")

    def run_case(name, mutate, expect_problem):
        with tempfile.TemporaryDirectory(prefix="marguerite-visual-baseline-") as tmp:
            local_registry = materialize(tmp)
            mutate(tmp, local_registry)
            problems = validate_visual_baseline(tmp, local_registry, palette, spec)
            got = bool(problems)
            cases.append((name, got, expect_problem, problems))

    token_rel = None
    with open(registry_path, "r", encoding="utf-8") as fh:
        for entry in json.load(fh).get("tokenFiles", []):
            if isinstance(entry, dict) and entry.get("definitionOnly"):
                token_rel = str(entry["path"])
                break
    if token_rel is None:
        print("SELFTEST baseline: FAIL no definition-only token file registered")
        return 1

    def token_path(root):
        return os.path.join(root, token_rel.replace("/", os.sep))

    def patch(root, old, new):
        path = token_path(root)
        with open(path, "r", encoding="utf-8") as fh:
            text = fh.read()
        if old not in text:
            raise AssertionError("self-test anchor not found in %s: %r" % (token_rel, old))
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text.replace(old, new, 1))

    run_case("baseline-untouched", lambda root, reg: None, False)
    run_case("value-drift", lambda root, reg: patch(root, "--vb-fs-9pt: 12px", "--vb-fs-9pt: 13px"), True)
    run_case("unregistered-token", lambda root, reg: patch(root, "--vb-cream:", "--vb-made-up: 1px;\n  --vb-cream:"), True)
    run_case("missing-token", lambda root, reg: patch(root, "--vb-table-row-h-2: 50.67px;", ""), True)
    run_case("emit-false-leak", lambda root, reg: patch(root, "--vb-cream:", "--vb-figure-orange: #D98E32;\n  --vb-cream:"), True)

    def break_increment(root, reg):
        with open(reg, "r", encoding="utf-8") as fh:
            registry = json.load(fh)
        registry["webIncrements"]["radius"]["tokens"][0]["definedIn"] = "webui/src/assets/does-not-exist.css"
        with open(reg, "w", encoding="utf-8") as fh:
            json.dump(registry, fh, ensure_ascii=False)

    run_case("broken-increment-pointer", break_increment, True)

    ok = True
    for name, got, expect, problems in cases:
        status = "OK" if got == expect else "BROKEN"
        if got != expect:
            ok = False
        print("SELFTEST baseline case=%s expect=%s got=%s problems=%d %s"
              % (name, "red" if expect else "green", "red" if got else "green", len(problems), status))
        if got != expect:
            for line in problems[:5]:
                print("  " + line)
    return 0 if ok else 1


def run_self_test(spec, palette, surfaces, registry_path):
    if not os.path.isdir(FIXTURE_ROOT):
        print("SELFTEST: FAIL fixture root not found: %s" % FIXTURE_ROOT)
        return 1
    ok = True
    for case, expected in SELFTEST_CASES:
        case_root = os.path.join(FIXTURE_ROOT, case)
        if not os.path.isdir(case_root):
            print("SELFTEST case=%s expect=%d got=MISSING BROKEN" % (case, expected))
            ok = False
            continue
        scanner = run_scan(spec, palette, surfaces, root_override=case_root)
        got = 1 if scanner.findings else 0
        status = "OK" if got == expected else "BROKEN"
        if got != expected:
            ok = False
        print("SELFTEST case=%s expect=%d got=%d findings=%d %s"
              % (case, expected, got, len(scanner.findings), status))
        if got != expected:
            for line in scanner.findings:
                print("  " + line)
    baseline_rc = baseline_self_test(spec, palette, registry_path)
    if baseline_rc != 0:
        ok = False
    print("SELFTEST: %s cases=%d" % ("PASS" if ok else "FAIL", len(SELFTEST_CASES)))
    return 0 if ok else 1


def main(argv=None):
    parser = argparse.ArgumentParser(description="Cross-surface brand colour single-source guard.")
    parser.add_argument("--spec", default=DEFAULT_SPEC, help="path to brand/spec/surface-tokens.json")
    parser.add_argument("--palette", default=DEFAULT_PALETTE, help="path to brand/spec/palette.json")
    parser.add_argument("--baseline", default=DEFAULT_BASELINE, help="path to brand/spec/visual-baseline.json")
    parser.add_argument("--root", help="scan this directory instead of the spec's surfaces")
    parser.add_argument("--surface", help="with --root: restrict role names to this surface id")
    parser.add_argument("--self-test", action="store_true", help="run the fixture cases and exit")
    args = parser.parse_args(argv)

    spec = load_json(args.spec, "spec")
    palette = load_json(args.palette, "palette")
    surfaces = spec.get("surfaces") or []
    if not surfaces:
        print("CROSS_SURFACE_BRAND: FAIL spec declares no surfaces")
        return 1

    problems = validate_spec(spec, palette, args.spec, args.palette)
    if problems:
        for problem in problems:
            print("FAIL spec %s" % problem)
        print("CROSS_SURFACE_BRAND: FAIL findings=%d (spec/palette authority)" % len(problems))
        return 1

    if args.self_test:
        return run_self_test(spec, palette, surfaces, args.baseline)

    if not args.root:
        baseline_problems = validate_visual_baseline(REPO_ROOT, args.baseline, palette, spec)
        if baseline_problems:
            for problem in baseline_problems:
                print("FAIL baseline %s" % problem)
            print("CROSS_SURFACE_BRAND: FAIL findings=%d (visual baseline registry)" % len(baseline_problems))
            return 1

    scanner = run_scan(spec, palette, surfaces, root_override=args.root, surface_override=args.surface)
    return emit(scanner, spec)


if __name__ == "__main__":
    sys.exit(main())
