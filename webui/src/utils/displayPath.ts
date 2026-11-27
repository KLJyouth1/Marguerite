// Absolute paths are useful facts, but they leak the local account name and make
// a 120-character Windows path overflow every list row. This helper keeps the
// signal (roughly where the file is, and its name) while shrinking the noise.
//
// The browser cannot read `%USERPROFILE%` / `$HOME`, so the home directory is
// recognised heuristically. When the prefix is not recognised the path is still
// shortened by segment count — never rebased onto a guessed home.

const HOME_COLLAPSED = '~'
const ELLIPSIS = '…'
const DEFAULT_MAX_SEGMENTS = 3
const DEFAULT_MAX_CHARS = 48

export interface FormatPathOptions {
  /** Total segments kept before the middle is elided (first + last two stay). */
  maxSegments?: number
  /** Hard character ceiling; longer results are tail-truncated with `…`. */
  maxChars?: number
}

/** Windows uses `\`; POSIX uses `/`. Mixed input follows the dominant separator. */
function detectSeparator(path: string): '\\' | '/' {
  if (path.includes('\\') && !path.startsWith('/')) return '\\'
  return '/'
}

/**
 * Replace a user home prefix with `~`:
 *   `C:\Users\<name>\…` → `~\…`, `/home/<name>/…` and `/Users/<name>/…` → `~/…`
 */
function collapseHome(path: string, separator: '\\' | '/'): string {
  if (separator === '\\') {
    return path.replace(/^[A-Za-z]:\\Users\\[^\\]+/i, HOME_COLLAPSED)
  }
  return path.replace(/^\/(?:home|Users)\/[^/]+/, HOME_COLLAPSED)
}

/**
 * Shrink an absolute path for display.
 *
 * - `C:\Users\<any>\…`, `/home/<any>/…`, `/Users/<any>/…` collapse to `~`.
 * - More than `maxSegments` segments keep the first and the last two, with `…`
 *   standing in for the elided middle.
 * - Results longer than `maxChars` are tail-truncated with `…`.
 * - Empty and non-path strings (no separator) are returned unchanged.
 */
export function formatPathForDisplay(
  path: string,
  opts: FormatPathOptions = {},
): string {
  const source = typeof path === 'string' ? path.trim() : ''
  if (!source) return ''
  // A bare label (`README.md`, `Unable to open file`) is not a path: leave it alone.
  if (!source.includes('/') && !source.includes('\\')) return source

  const separator = detectSeparator(source)
  const collapsed = collapseHome(source, separator)
  let prefix = ''
  let body: string

  if (separator === '\\') {
    if (collapsed.startsWith(`~\\`)) {
      prefix = HOME_COLLAPSED
      body = collapsed.slice(2)
    } else if (/^[A-Za-z]:\\/.test(collapsed)) {
      // Keep the drive as the first segment instead of a prefix: `C:\…\b\c`.
      prefix = ''
      body = collapsed
    } else {
      body = collapsed
    }
  } else if (collapsed.startsWith('~/')) {
    prefix = HOME_COLLAPSED
    body = collapsed.slice(2)
  } else if (collapsed.startsWith('/')) {
    prefix = '/'
    body = collapsed.slice(1)
  } else {
    body = collapsed
  }

  const segments = body.split(separator).filter(segment => segment.length > 0)
  if (!segments.length) return source

  const maxSegments = Math.max(1, opts.maxSegments ?? DEFAULT_MAX_SEGMENTS)
  const kept = segments.length > maxSegments
    ? [segments[0], ELLIPSIS, ...segments.slice(-2)]
    : segments

  let result = kept.join(separator)
  if (prefix === '/') result = `/${result}`
  else if (prefix) result = `${prefix}${separator}${result}`

  const maxChars = Math.max(1, opts.maxChars ?? DEFAULT_MAX_CHARS)
  if (result.length > maxChars) {
    result = `${result.slice(0, Math.max(0, maxChars - 1))}${ELLIPSIS}`
  }
  return result
}

/**
 * 取路径最后一段（目录名）。
 *
 * 用于读屏标签：侧栏可见文本只显示目录名，`aria-label` 却念出整条本机路径
 * （`D:\Downloads\Marguerite`）—— 既冗长又把用户主目录结构报给了旁听者。
 * 让读屏听到与屏幕一致的短名，完整路径留在可见的 tooltip 里。
 */
export function pathBasename(path: string): string {
  const source = typeof path === 'string' ? path.trim() : ''
  if (!source) return ''
  const parts = source.split(/[\\/]+/).filter(part => part.length > 0)
  return parts.length ? parts[parts.length - 1] : source
}
