import * as vscode from 'vscode';
import * as path from 'path';
import * as fs from 'fs';
import { spawn, spawnSync } from 'child_process';

// ── Helpers ────────────────────────────────────────────────────────

function isGroup(value: unknown): boolean {
  return typeof value === 'object' && value !== null && !Array.isArray(value) && !('--cmd' in value);
}

/** Reserved metadata fields; ordinary alias keys may start with `-`. */
const METADATA_KEYS = new Set([
  '--cmd',
  '--cwd',
  '--mode',
  '--desc',
  '--private',
  '--recursive',
  '--paths',
  '--var',
]);

function isMetadataKey(key: string): boolean {
  return METADATA_KEYS.has(key);
}

/** Direct-exec argv of `[1, program, args...]`; null when not that shape. */
function execArrayArgv(value: unknown): string[] | null {
  if (!Array.isArray(value) || value.length < 2 || value[0] !== 1) return null;
  const argv = value.slice(1);
  if (!argv.every((item): item is string => typeof item === 'string')) return null;
  if (!argv[0]) return null;
  return argv;
}

/** Sequence paths of `[2, "dev.lint", ...]` or `[3, "lint", ...]`; null when not that shape. */
function sequenceArrayPaths(value: unknown): string[] | null {
  if (!Array.isArray(value) || value.length < 2 || (value[0] !== 2 && value[0] !== 3)) return null;
  const paths = value.slice(1);
  if (!paths.every((item): item is string => typeof item === 'string' && item.length > 0)) {
    return null;
  }
  return paths;
}

/** Join a valid command array into one display string; null when invalid. */
function commandArrayText(value: unknown): string | null {
  if (!Array.isArray(value) || value.length === 0) return null;
  const sequence = sequenceArrayPaths(value);
  if (sequence) return `-> ${sequence.join(', ')}`;
  const argv = execArrayArgv(value);
  if (argv) return argv.join(' ');
  const items = value[0] === 0 ? value.slice(1) : value;
  if (items.length === 0) return null;
  if (!items.every((item): item is string => typeof item === 'string')) return null;
  return items.join(' ');
}

/** Text of a command value: a plain string or a valid command array. */
function commandValueText(value: unknown): string | null {
  if (typeof value === 'string') return value.trim() ? value : null;
  const joined = commandArrayText(value);
  return joined && joined.trim() ? joined : null;
}

/** Text of a `--desc` value: a plain string, or a `{ zh, en }` object for the editor language. */
function descriptionText(value: unknown): string {
  if (typeof value === 'string') return value;
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return '';
  const desc = value as Record<string, unknown>;
  const zh = typeof desc.zh === 'string' ? desc.zh : '';
  const en = typeof desc.en === 'string' ? desc.en : '';
  return vscode.env.language.toLowerCase().startsWith('zh') ? zh || en : en || zh;
}

function resolvePath(obj: Record<string, unknown>, dotPath: string): unknown {
  let curr: unknown = obj;
  for (const part of dotPath.split('.')) {
    if (typeof curr !== 'object' || curr === null || Array.isArray(curr)) return undefined;
    curr = (curr as Record<string, unknown>)[part];
  }
  return curr;
}

/**
 * Filename suffix used by editor event filters.
 *
 * This is deliberately not validation: whether a name is a usable alias
 * file is decided by `byk -c check`, so invalid names still reach `check`
 * and show up in the Problems panel.
 */
function hasBykFileSuffix(filename: string): boolean {
  return filename.endsWith('.byk.json');
}

// ── Alias lookup ───────────────────────────────────────────────────

/** An alias addressed by a `--scope` file key plus space-separated words. */
interface AliasAddress {
  /** The file key for `--scope`, e.g. `run`, or `.` for `.byk.json`. */
  scope: string;
  /** The alias path inside that file, one word per nested group. */
  words: string[];
}

interface AliasItem extends AliasAddress {
  label: string;
  description: string;
}

/** A runnable alias found at the cursor, plus its raw config value. */
interface AliasHit extends AliasAddress {
  value: unknown;
}

/** Human-readable form of an address, e.g. `run dev build`. */
function addressText(address: AliasAddress): string {
  return `${address.scope} ${address.words.join(' ')}`;
}

/**
 * The `--scope` CLI argument for a file key.
 *
 * A bare name addresses a tap in the CLI, so local files must be passed as
 * explicit relative paths: `run` → `./run`, while `.` stays `.`.
 */
function scopeArg(scope: string): string {
  return scope === '.' ? scope : `./${scope}`;
}

/**
 * Flatten all runnable aliases in a single .byk.json file.
 * Skips reserved metadata fields (--cmd, --cwd, etc.).
 * @param scope  The file key for `--scope`, e.g. "run" or "."
 */
function flattenAliases(
  obj: Record<string, unknown>,
  scope: string,
  prefix: string[] = [],
): AliasItem[] {
  const items: AliasItem[] = [];
  for (const [key, value] of Object.entries(obj)) {
    // Skip reserved metadata fields and the root-level JSON Schema declaration.
    if (isMetadataKey(key) || (prefix.length === 0 && key === '$schema')) continue;

    const words = [...prefix, key];

    if (typeof value === 'string') {
      items.push({
        label: addressText({ scope, words }),
        description: value,
        scope,
        words,
      });
    } else if (Array.isArray(value)) {
      const cmd = commandArrayText(value);
      if (cmd) {
        items.push({
          label: addressText({ scope, words }),
          description: cmd,
          scope,
          words,
        });
      }
    } else if (typeof value === 'object' && value !== null && !Array.isArray(value) && '--cmd' in value) {
      // Object‑mode alias: { --cmd, --cwd?, --mode?, --desc? }
      const v = value as Record<string, unknown>;
      const cmd = commandValueText(v['--cmd']) ?? '';
      const desc = descriptionText(v['--desc']);
      const parts = desc ? [desc] : [cmd];
      if (v['--cwd']) parts.push(`cwd:${v['--cwd']}`);
      const mode = readMode(v['--mode']);
      if (mode !== 'normal') parts.push(mode);
      items.push({
        label: addressText({ scope, words }),
        description: parts.join('  '),
        scope,
        words,
      });
    } else if (isGroup(value)) {
      items.push(...flattenAliases(value as Record<string, unknown>, scope, words));
    }
  }

  return items;
}

/**
 * Find the alias at the cursor position. Reuses findKeyPositions
 * and reverse-looks up by line number.
 */
function getAliasAtCursor(
  config: Record<string, unknown>,
  document: vscode.TextDocument,
  lineNumber: number,
  colNumber: number,
  fileKey: string,
): AliasHit | null {
  // Collect all keys on the cursor line, pick the nearest one to the left
  let bestPath = '';
  let bestCol = -1;

  for (const [aliasPath, range] of findKeyPositions(document)) {
    if (range.start.line !== lineNumber) continue;
    if (range.start.character > colNumber) continue; // key starts after cursor
    if (range.start.character > bestCol) {
      bestCol = range.start.character;
      bestPath = aliasPath;
    }
  }

  if (!bestPath) return null;

  // Determine the executable alias path.
  // If cursor is on a metadata field (e.g. "build.--cmd"), resolve to parent.
  const parts = bestPath.split('.');
  if (parts[0] === '$schema') return null; // root‑level JSON Schema declaration
  if (isMetadataKey(parts[0])) return null; // root‑level metadata field
  while (parts.length > 0 && isMetadataKey(parts[parts.length - 1])) {
    parts.pop();
  }
  if (parts.length === 0) return null;
  const execPath = parts.join('.');

  const value = resolvePath(config, execPath);
  const address = { scope: fileKey, words: execPath.split('.') };
  if (typeof value === 'string') return { ...address, value };
  if (commandArrayText(value) !== null) return { ...address, value };
  if (typeof value === 'object' && value !== null && !Array.isArray(value) && '--cmd' in value) return { ...address, value };
  return null; // group — not executable
}

// ── Key Position Map ───────────────────────────────────────────────
function findKeyPositions(document: vscode.TextDocument): Map<string, vscode.Range> {
  const map = new Map<string, vscode.Range>();
  const text = document.getText();
  // Strip JSON string content so braces inside strings don't confuse depth tracking
  const clean = text.replace(/"([^"\\]|\\.)*"/g, '""');

  // Count braces before each line to determine nesting depth
  const lines = text.split('\n');
  const cleanLines = clean.split('\n');
  const keyStack: string[] = [];
  let cleanHead = '';

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const baseOpen = (cleanHead.match(/\{/g) || []).length;
    const baseClose = (cleanHead.match(/\}/g) || []).length;

    // Global match — one line may have multiple keys
    const keyRegex = /"([^"]+)"\s*:\s*/g;
    let keyMatch: RegExpExecArray | null;
    while ((keyMatch = keyRegex.exec(line)) !== null) {
      const key = keyMatch[1];
      const keyStart = keyMatch.index;
      const keyEnd = keyStart + key.length + 2; // +2 for the quotes

      // Count braces in the original line before this key (string‑aware),
      // so keys later on the same line see nesting from earlier keys/braces.
      let inlineOpen = 0, inlineClose = 0;
      let inString = false, esc = false;
      for (let c = 0; c < keyStart && c < line.length; c++) {
        const ch = line[c];
        if (esc) { esc = false; continue; }
        if (ch === '\\') { esc = true; continue; }
        if (ch === '"') { inString = !inString; continue; }
        if (!inString) {
          if (ch === '{') inlineOpen++;
          if (ch === '}') inlineClose++;
        }
      }

      const depth = Math.max(0, (baseOpen + inlineOpen) - (baseClose + inlineClose) - 1);

      keyStack.length = depth;
      keyStack.push(key);
      const fullPath = keyStack.join('.');

      map.set(fullPath, new vscode.Range(i, keyStart, i, keyEnd));
    }

    cleanHead += cleanLines[i] + '\n';
  }

  return map;
}

// ── --cwd / --paths Path Completion ──────────────────────────────────

/** Return whether the cursor sits inside a "--cwd" string value. */
function isInCwdValue(
  document: vscode.TextDocument,
  position: vscode.Position,
): { valueStart: number; line: string } | null {
  const line = document.lineAt(position.line).text;
  const m = line.match(/"--cwd"\s*:\s*"/);
  if (!m || m.index === undefined) return null;
  const valueStart = m.index + m[0].length;
  if (position.character <= valueStart) return null;
  // Cursor must be before the closing quote
  const closeIdx = line.indexOf('"', valueStart);
  if (closeIdx !== -1 && position.character > closeIdx) return null;
  return { valueStart, line };
}

/** Return whether the cursor sits inside a "--paths" array string element. */
function isInPathsValue(
  document: vscode.TextDocument,
  position: vscode.Position,
): { valueStart: number; line: string } | null {
  const text = document.getText();
  const offset = document.offsetAt(position);

  // Find the last "--paths" before the cursor
  const pathsPattern = /"--paths"\s*:\s*\[/g;
  let match: RegExpExecArray | null;
  let lastPathsEnd = -1;

  while ((match = pathsPattern.exec(text)) !== null) {
    if (match.index >= offset) break;
    lastPathsEnd = match.index + match[0].length;
  }

  if (lastPathsEnd === -1) return null;

  // Count bracket balance from after [ to cursor, skipping strings
  let bracketBalance = 0;
  let inString = false;
  let esc = false;
  for (let i = lastPathsEnd; i < offset; i++) {
    const ch = text[i];
    if (esc) { esc = false; continue; }
    if (ch === '\\') { esc = true; continue; }
    if (ch === '"') { inString = !inString; continue; }
    if (!inString) {
      if (ch === '[') bracketBalance++;
      if (ch === ']') bracketBalance--;
    }
  }

  // bracketBalance === 0 means we're still inside the array (no closing ] passed)
  if (bracketBalance !== 0) return null;

  // Check if cursor is inside a string value on the current line
  const line = document.lineAt(position.line).text;
  const strPattern = /"([^"\\]|\\.)*"/g;
  while ((match = strPattern.exec(line)) !== null) {
    const strStart = match.index;
    const strEnd = strStart + match[0].length;
    if (position.character > strStart && position.character < strEnd) {
      // Verify this string is after --paths[ in the document
      const lineStartOffset = document.offsetAt(new vscode.Position(position.line, 0));
      if (lineStartOffset + strStart >= lastPathsEnd) {
        return { valueStart: strStart + 1, line }; // +1 to skip opening quote
      }
    }
  }

  return null;
}

/** Resolve completion items for a partial path. */
function resolvePathCompletions(
  partialPath: string,
  fileDir: string,
  valueStart: number,
  position: vscode.Position,
): vscode.CompletionItem[] | undefined {
  let searchDir: string;

  if (partialPath.startsWith('/')) {
    const lastSlash = partialPath.lastIndexOf('/');
    searchDir = partialPath.substring(0, lastSlash + 1) || '/';
  } else if (partialPath.startsWith('~/')) {
    const home = process.env.HOME || '/';
    const rel = partialPath.slice(2);
    const lastSlash = rel.lastIndexOf('/');
    searchDir = path.join(home, lastSlash >= 0 ? rel.slice(0, lastSlash + 1) : '');
  } else {
    const resolved = path.join(fileDir, partialPath);
    const lastSlash = resolved.lastIndexOf('/');
    searchDir = resolved.slice(0, lastSlash + 1);
  }

  // --cwd / --paths point at arbitrary directories, so this is a plain
  // filesystem listing rather than a scan of the alias space.
  let entries: fs.Dirent[];
  try {
    entries = fs.readdirSync(searchDir, { withFileTypes: true });
  } catch {
    return undefined;
  }

  const prefix = partialPath.slice(partialPath.lastIndexOf('/') + 1);
  const items: vscode.CompletionItem[] = [];

  for (const entry of entries) {
    if (entry.name.startsWith('.') && prefix === '') continue;
    if (prefix && !entry.name.toLowerCase().startsWith(prefix.toLowerCase())) continue;

    const item = new vscode.CompletionItem(entry.name);
    item.kind = entry.isDirectory()
      ? vscode.CompletionItemKind.Folder
      : vscode.CompletionItemKind.File;

    item.range = new vscode.Range(
      position.line,
      valueStart + partialPath.lastIndexOf('/') + 1,
      position.line,
      position.character,
    );
    item.insertText = entry.name + (entry.isDirectory() ? '/' : '');
    item.sortText = (entry.isDirectory() ? '0' : '1') + entry.name;

    items.push(item);
  }

  return items;
}

const BUILTIN_VARIABLES: ReadonlyArray<{ name: string; description: string }> = [
  { name: 'byk_dir', description: '`~/.byk`：byk 的资源根目录' },
  { name: 'work_dir', description: '调用 byk 时的目录，不受 `--cwd` 影响' },
  { name: 'file_dir', description: '当前别名文件所在目录' },
  {
    name: 'file_stem',
    description: '当前别名文件自身的主名（`tool.byk.json` → `tool`，匿名文件用 `@`），可直接拼进任意字段',
  },
  {
    name: 'deps_dir',
    description: '当前别名文件的专属依赖目录（`<文件目录>/.byk_deps/<文件名>`，匿名文件用 `@`）；byk 不创建也不安装',
  },
  {
    name: 'deps_pip_bin',
    description: '专属目录里 venv 的 `bin`（Windows 是 `Scripts`），可直接放进 `--paths`',
  },
  {
    name: 'deps_npm_bin',
    description: '专属目录里的 `node_modules/.bin`，可直接放进 `--paths`',
  },
  {
    name: 'cwd_node_bin',
    description: '别名工作目录下的 `node_modules/.bin`；只在 `--paths` 中按 `--cwd` 解析',
  },
  { name: 'python', description: '跨平台 Python 命令名：Unix 是 `python3`，Windows 是 `python`' },
  {
    name: 'py_venv_init',
    description: '在 `${deps_dir}/.venv` 建 venv 的成品命令（路径已按目标 shell 加引号），写进 `--cmd`',
  },
  {
    name: 'init_deps',
    description: '建专属目录并在 `.byk_deps` 容器写 `.gitignore`（内容 `*`）的成品命令，幂等、可反复执行，写进 `--cmd`',
  },
];

const BUILTIN_NAMES = new Set(BUILTIN_VARIABLES.map((variable) => variable.name));

/** Alias argument placeholders — fixed meaning, not declarable through `--var`. */
const ARGUMENT_PLACEHOLDERS: ReadonlyArray<{ name: string; description: string }> = [
  { name: 'args', description: '所有原始参数；不消耗参数位置' },
  {
    name: '...args',
    description: '剩余参数：去掉已被其他占位符消耗的位置；不消耗参数位置',
  },
];

/** Names the CLI refuses to declare in `--var`; they would shadow placeholders. */
const RESERVED_VARIABLE_NAMES = new Set(['args']);

/** Skip a JSON string literal that starts at `start` (a double quote). */
function skipJsonString(text: string, start: number): number {
  let i = start + 1;
  while (i < text.length) {
    if (text[i] === '\\') {
      i += 2;
      continue;
    }
    if (text[i] === '"') return i + 1;
    i++;
  }
  return text.length;
}

/** Skip whitespace and JSONC comments (line and block). */
function skipJsonTrivia(text: string, start: number): number {
  let i = start;
  while (i < text.length) {
    const ch = text[i];
    if (ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r') {
      i++;
      continue;
    }
    if (ch === '/' && text[i + 1] === '/') {
      i += 2;
      while (i < text.length && text[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && text[i + 1] === '*') {
      i += 2;
      while (i < text.length && !(text[i] === '*' && text[i + 1] === '/')) i++;
      i = Math.min(i + 2, text.length);
      continue;
    }
    break;
  }
  return i;
}

/** Locate the `{` of the root-level `--var` object, if any. */
function findVarObjectStart(text: string): number | undefined {
  let i = skipJsonTrivia(text, 0);
  if (text[i] !== '{') return undefined;

  let depth = 0;
  let expectingKey = false;
  while (i < text.length) {
    const ch = text[i];
    if (ch === '{' || ch === '[') {
      depth++;
      expectingKey = ch === '{';
      i = skipJsonTrivia(text, i + 1);
      continue;
    }
    if (ch === '}' || ch === ']') {
      depth--;
      expectingKey = false;
      i = skipJsonTrivia(text, i + 1);
      continue;
    }
    if (ch === ',') {
      expectingKey = depth === 1;
      i = skipJsonTrivia(text, i + 1);
      continue;
    }
    if (ch === '"') {
      const end = skipJsonString(text, i);
      if (depth === 1 && expectingKey && text.slice(i + 1, end - 1) === '--var') {
        let colon = skipJsonTrivia(text, end);
        if (text[colon] === ':') {
          colon = skipJsonTrivia(text, colon + 1);
          if (text[colon] === '{') return colon;
        }
      }
      expectingKey = false;
      i = skipJsonTrivia(text, end);
      continue;
    }
    i = skipJsonTrivia(text, i + 1);
  }
  return undefined;
}

/** Collect the keys directly inside the object that starts at `openBrace`. */
function collectObjectKeys(text: string, openBrace: number): string[] {
  const keys: string[] = [];
  let i = skipJsonTrivia(text, openBrace + 1);
  let depth = 1;
  let expectingKey = true;

  while (i < text.length) {
    const ch = text[i];
    if (ch === '}' || ch === ']') {
      depth--;
      if (depth === 0) break;
      expectingKey = false;
      i = skipJsonTrivia(text, i + 1);
      continue;
    }
    if (ch === '{' || ch === '[') {
      depth++;
      expectingKey = false;
      i = skipJsonTrivia(text, i + 1);
      continue;
    }
    if (ch === ',') {
      expectingKey = depth === 1;
      i = skipJsonTrivia(text, i + 1);
      continue;
    }
    if (ch === '"') {
      const end = skipJsonString(text, i);
      if (depth === 1 && expectingKey) keys.push(text.slice(i + 1, end - 1));
      expectingKey = false;
      i = skipJsonTrivia(text, end);
      continue;
    }
    i = skipJsonTrivia(text, i + 1);
  }
  return keys;
}

/**
 * Read the file's root `--var` keys without parsing JSON: the document is
 * usually mid-edit, so comments, trailing commas, and unfinished objects
 * must not break completion.
 */
function collectDeclaredVariables(document: vscode.TextDocument): string[] {
  const text = document.getText();
  if (!text.includes('--var')) return [];

  const openBrace = findVarObjectStart(text);
  if (openBrace === undefined) return [];

  const names = new Set<string>();
  for (const key of collectObjectKeys(text, openBrace)) {
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key) && !RESERVED_VARIABLE_NAMES.has(key)) {
      names.add(key);
    }
  }
  return [...names];
}

/** True when the cursor sits inside a JSON string on the given line. */
function isInsideJsonString(line: string, character: number): boolean {
  let inString = false;
  for (let i = 0; i < character; i++) {
    const ch = line[i];
    if (inString && ch === '\\') {
      i++; // skip the escaped character
      continue;
    }
    if (ch === '"') inString = !inString;
  }
  return inString;
}

/**
 * Complete `${...}` names after the user types `$` or `${`.
 *
 * Candidates are the file's `--var` declarations (custom first, shadowing
 * built-ins of the same name), the built-in directory variables, and the
 * `${args}` / `${...args}` argument placeholders. Shell variables like
 * `$HOME` simply filter down to no items.
 */
function resolveVariableCompletions(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.CompletionItem[] | undefined {
  const line = document.lineAt(position.line).text;
  if (!isInsideJsonString(line, position.character)) return undefined;

  const before = line.substring(0, position.character);
  // Dots are allowed so a partially typed `${...args}` keeps matching.
  const match = /\$(\{?)([A-Za-z0-9_.]*)$/.exec(before);
  if (!match) return undefined;

  const dollar = position.character - match[0].length;
  // An odd number of backslashes means the dollar is escaped: `\${...}`
  // belongs to the shell and must stay literal.
  let backslashes = 0;
  for (let i = dollar - 1; i >= 0 && line[i] === '\\'; i--) backslashes++;
  if (backslashes % 2 === 1) return undefined;

  const brace = match[1] === '{';
  const partial = match[2].toLowerCase();
  const closingBraceAlreadyTyped = brace && line[position.character] === '}';
  const replaceStart = dollar + (brace ? 2 : 1);

  const declared = collectDeclaredVariables(document);
  const declaredNames = new Set(declared);
  const candidates = [
    ...declared.map((name) => ({
      name,
      detail: 'byk 自定义变量',
      description: BUILTIN_NAMES.has(name)
        ? '自定义变量，覆盖同名内置变量'
        : '自定义变量（`--var`）',
      rank: '0',
    })),
    ...BUILTIN_VARIABLES.filter((variable) => !declaredNames.has(variable.name)).map(
      (variable) => ({
        name: variable.name,
        detail: 'byk 内置变量',
        description: variable.description,
        rank: '1',
      }),
    ),
    ...ARGUMENT_PLACEHOLDERS.map((placeholder) => ({
      name: placeholder.name,
      detail: 'byk 别名占位符',
      description: placeholder.description,
      rank: '2',
    })),
  ];

  const items = candidates
    .filter((candidate) => candidate.name.toLowerCase().startsWith(partial))
    .map((candidate) => {
      const item = new vscode.CompletionItem(
        `\${${candidate.name}}`,
        vscode.CompletionItemKind.Variable,
      );
      item.filterText = candidate.name;
      item.insertText = brace
        ? closingBraceAlreadyTyped
          ? candidate.name
          : `${candidate.name}}`
        : `{${candidate.name}}`;
      item.range = new vscode.Range(
        position.line,
        replaceStart,
        position.line,
        position.character,
      );
      item.detail = candidate.detail;
      item.documentation = new vscode.MarkdownString(candidate.description);
      item.sortText = `${candidate.rank}${candidate.name}`;
      return item;
    });

  return items.length > 0 ? items : undefined;
}

const bykCompletionProvider: vscode.CompletionItemProvider = {
  provideCompletionItems(document, position) {
    const variables = resolveVariableCompletions(document, position);
    if (variables) return variables;

    const fileDir = path.dirname(document.uri.fsPath);

    // Check --cwd (single string value)
    const cwd = isInCwdValue(document, position);
    if (cwd) {
      const partialPath = cwd.line.substring(cwd.valueStart, position.character);
      return resolvePathCompletions(partialPath, fileDir, cwd.valueStart, position);
    }

    // Check --paths (array string element)
    const paths = isInPathsValue(document, position);
    if (paths) {
      const partialPath = paths.line.substring(paths.valueStart, position.character);
      return resolvePathCompletions(partialPath, fileDir, paths.valueStart, position);
    }

    return undefined;
  },
};

const bykTaskProvider: vscode.TaskProvider = {
  provideTasks(): vscode.ProviderResult<vscode.Task[]> {
    return []; // tasks are created via executeTask, not discovery
  },
  resolveTask(task: vscode.Task): vscode.ProviderResult<vscode.Task> {
    // Reconstruct with same definition — required by VS Code task resolution protocol
    return new vscode.Task(
      task.definition,
      task.scope ?? vscode.TaskScope.Workspace,
      task.name,
      task.source,
      task.execution,
    );
  },
};

// ── Binary resolution ──────────────────────────────────────────────
//
// One mechanism only: every candidate is a PATH entry, first match wins.
//
//   byk.priorityPaths    directories searched first, in array order
//   byk.secondarySource  which tier comes next — "bundled" (default) or
//                        "system"; the other one becomes the final fallback
//
// Directories that do not exist are skipped silently. A relative entry is
// rejected outright: PATH members resolve against the task's working
// directory, which the user cannot reason about from settings.json.
// Settings are read on every invocation, so edits apply without a reload.

/** Extension path, set during activate. */
let extPath = '';

const HOME_DIR = process.env.HOME || process.env.USERPROFILE || '/';
const IS_WINDOWS = process.platform === 'win32';
const BINARY_NAME = IS_WINDOWS ? 'byk.exe' : 'byk';

/** Expand a leading ~ to the user's home directory. */
function expandHome(p: string): string {
  if (p === '~') return HOME_DIR;
  if (p.startsWith('~/') || p.startsWith('~\\')) return path.join(HOME_DIR, p.slice(2));
  return p;
}

/** Expand ~ to the user's home directory (kept for --cwd resolution). */
function resolveTilde(p: string): string {
  return expandHome(p);
}

/** The name PATH is actually stored under — Windows uses `Path`, POSIX `PATH`. */
function pathEnvKey(): string {
  for (const key of Object.keys(process.env)) {
    if (key.toUpperCase() === 'PATH') return key;
  }
  return 'PATH';
}

/** Directory holding the binary shipped inside the extension package. */
function bundledDir(): string {
  return path.join(extPath, 'bin', `${process.platform}-${process.arch}`);
}

type BinarySource = 'bundled' | 'system';

interface BinarySettings {
  /** byk.priorityPaths with ~ expanded; entries that cannot be used land in `rejected`. */
  priorityPaths: string[];
  /** Entries this extension refuses to use, surfaced by the diagnostic report. */
  rejected: string[];
  source: BinarySource;
}

function binarySettings(): BinarySettings {
  const cfg = vscode.workspace.getConfiguration('byk');
  const raw = cfg.get<string[]>('priorityPaths', []) ?? [];
  const priorityPaths: string[] = [];
  const rejected: string[] = [];

  for (const entry of raw) {
    const trimmed = (entry ?? '').trim();
    if (!trimmed) continue;
    const expanded = expandHome(trimmed);
    if (path.isAbsolute(expanded)) priorityPaths.push(expanded);
    else rejected.push(trimmed);
  }

  return {
    priorityPaths,
    rejected,
    source: cfg.get<string>('secondarySource', 'bundled') === 'system' ? 'system' : 'bundled',
  };
}

function isDirectory(dir: string): boolean {
  try {
    return fs.statSync(dir).isDirectory();
  } catch {
    return false;
  }
}

/** process.env PATH as entries — empty segments are dropped (":" means cwd in POSIX). */
function systemDirs(): string[] {
  return (process.env[pathEnvKey()] || '')
    .split(path.delimiter)
    .map((dir) => dir.trim())
    .filter(Boolean);
}

/** Comparison key for a directory — case-insensitive on Windows. */
function dirKey(dir: string): string {
  const abs = path.resolve(dir);
  return IS_WINDOWS ? abs.toLowerCase() : abs;
}

function dedupeDirs(dirs: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const dir of dirs) {
    if (!dir) continue;
    const key = dirKey(dir);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(dir);
  }
  return out;
}

/** Ordered search directories — index 0 has the highest priority. */
function binaryDirs(): string[] {
  const { priorityPaths, source } = binarySettings();
  const head = priorityPaths.filter(isDirectory);

  const bundled = bundledDir();
  const system = systemDirs();
  const tail = source === 'system' ? [...system, bundled] : [bundled, ...system];

  return dedupeDirs([...head, ...tail]);
}

/** PATH handed to every shell / child process. */
function buildPath(): string {
  return binaryDirs().join(path.delimiter);
}

/**
 * Absolute path of the byk binary this extension would run, or null.
 *
 * Same first-match-wins rule the child processes get through PATH, but
 * checked up front so a missing binary is reported as such instead of
 * surfacing as a failed spawn.
 */
function resolvedBinary(): string | null {
  for (const dir of binaryDirs()) {
    const candidate = path.join(dir, BINARY_NAME);
    try {
      if (fs.statSync(candidate).isFile()) return candidate;
    } catch {
      // missing or broken symlink — keep looking
    }
  }
  return null;
}

// ── Alias File Diagnostics (Problems panel) ────────────────────────
//
// `byk -c check <dir> --json` scans `<dir>` (bare `byk -c check` only checks
// registered taps) and returns scan problems as JSON. The scan is not
// recursive, so results are kept per directory and merged by file: two
// directories that both scan the alias dir report the same items.

interface CheckItem {
  level: 'error' | 'warning';
  path: string;
  message: string;
}

interface CheckResponse {
  scanned: number;
  errors: number;
  warnings: number;
  items: CheckItem[];
}

/** Diagnostics per scanned directory. */
const checkByRoot = new Map<string, CheckItem[]>();
/** Every directory scanned at least once, so a binary change can re-run them. */
const checkRoots = new Set<string>();
/** Run generation per directory — a newer run supersedes an older one. */
const checkRuns = new Map<string, number>();
const checkTimers = new Map<string, NodeJS.Timeout>();

let diagnostics: vscode.DiagnosticCollection | undefined;

/** Call `byk -c check <root> --json` and parse the JSON. Null on any failure. */
function callCheck(root: string): Promise<CheckResponse | null> {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value: CheckResponse | null) => {
      if (settled) return;
      settled = true;
      resolve(value);
    };

    let child: ReturnType<typeof spawn>;
    try {
      child = spawn('byk', ['-c', 'check', root, '--json'], {
        cwd: root,
        env: { ...process.env, [pathEnvKey()]: buildPath() },
        windowsHide: true,
      });
    } catch {
      finish(null);
      return;
    }

    let stdout = '';
    const timer = setTimeout(() => child.kill(), 15000);
    child.stdout?.on('data', (chunk) => { stdout += chunk; });
    child.stderr?.resume();
    child.on('error', () => { clearTimeout(timer); finish(null); });
    child.on('close', (code) => {
      clearTimeout(timer);
      // `check` exits 1 on problems too; JSON on stdout is the verdict in both
      // cases. A CLI without `check <dir> --json` exits non-zero with no JSON.
      if (code !== 0 && code !== 1) {
        finish(null);
        return;
      }
      try {
        const payload = JSON.parse(stdout) as CheckResponse;
        finish(Array.isArray(payload.items) ? payload : null);
      } catch {
        finish(null);
      }
    });
  });
}

function scheduleCheck(root: string, delay = 0): void {
  checkRoots.add(root);
  const pending = checkTimers.get(root);
  if (pending) clearTimeout(pending);
  checkTimers.set(root, setTimeout(() => {
    checkTimers.delete(root);
    void refreshCheck(root);
  }, delay));
}

async function refreshCheck(root: string): Promise<void> {
  const run = (checkRuns.get(root) ?? 0) + 1;
  checkRuns.set(root, run);

  const payload = await callCheck(root);
  if (checkRuns.get(root) !== run) return;

  if (payload === null) checkByRoot.delete(root);
  else checkByRoot.set(root, payload.items);
  renderDiagnostics();
}

/** Rebuild the whole collection; overlapping scans are deduped by file + message. */
function renderDiagnostics(): void {
  if (!diagnostics) return;

  const byFile = new Map<string, { uri: vscode.Uri; items: CheckItem[] }>();
  const seen = new Set<string>();

  for (const items of checkByRoot.values()) {
    for (const item of items) {
      const uri = vscode.Uri.file(item.path);
      const key = `${uri.toString()}\u0000${item.level}\u0000${item.message}`;
      if (seen.has(key)) continue;
      seen.add(key);

      let entry = byFile.get(uri.toString());
      if (!entry) {
        entry = { uri, items: [] };
        byFile.set(uri.toString(), entry);
      }
      entry.items.push(item);
    }
  }

  diagnostics.clear();
  for (const { uri, items } of byFile.values()) {
    diagnostics.set(
      uri,
      items.map((item) => {
        // `check` reports per file, not per line; point at the file start.
        const diagnostic = new vscode.Diagnostic(
          new vscode.Range(0, 0, 0, 0),
          item.message,
          item.level === 'error'
            ? vscode.DiagnosticSeverity.Error
            : vscode.DiagnosticSeverity.Warning,
        );
        diagnostic.source = 'byk';
        return diagnostic;
      }),
    );
  }
}

// ── Run Alias ──────────────────────────────────────────────────────

/** Run an alias as a VS Code Task — preserves task output formatting. */
function runAliasTask(address: AliasAddress, cwd: string) {
  const options: vscode.ShellExecutionOptions = {
    cwd,
    env: { [pathEnvKey()]: buildPath() },
  };
  const command = ['byk', '--scope', scopeArg(address.scope), ...address.words].join(' ');

  // PowerShell treats @ as the splat operator — escape every @ with a backtick.
  // cmd.exe, bash, zsh don't need this, and backtick would be literal there.
  const shellPath = vscode.env.shell || '';
  const isPowerShell = /powershell|pwsh/i.test(shellPath);
  const cmd = isPowerShell ? command.replace(/@/g, '`@') : command;

  const task = new vscode.Task(
    { type: 'byk' },
    vscode.TaskScope.Workspace,
    addressText(address),
    'byk',
    new vscode.ShellExecution(cmd, options),
  );
  task.presentationOptions = {
    echo: true,
    focus: true,
    reveal: vscode.TaskRevealKind.Always,
    panel: vscode.TaskPanelKind.Shared,
    showReuseMessage: true,
  };
  vscode.tasks.executeTask(task);
}

// ── Run Alias Directly (bypass byk) ───────────────────────────────

type AliasMode = 'normal' | 'interactive' | 'silent';

interface ResolveResult {
  key: string;
  source: string;
  sourcePath: string | null;
  /** Omitted for sequence aliases. */
  command?: string;
  /** Direct-exec argv; omitted by the CLI for shell and sequence aliases. */
  argv?: string[];
  /** Sequence target paths; present only for sequence aliases (modes 2 and 3). */
  sequence?: string[];
  cwd: string;
  paths: string[];
  mode?: AliasMode;
  /** Derived from `mode`; kept so a CLI that still only reports this stays safe. */
  interactive: boolean;
  description: string | null;
}

/**
 * Effective mode of a resolved alias.
 *
 * Prefers the authoritative `mode` field and falls back to the legacy
 * boolean — falling back the other way round would treat every alias as
 * `normal` and run interactive ones without their confirmation.
 */
function resolvedMode(resolved: ResolveResult): AliasMode {
  if (resolved.mode) return resolved.mode;
  return resolved.interactive ? 'interactive' : 'normal';
}

/**
 * Call `byk --only-resolve --scope <PATH> <key>` (JSON is the only output) and parse it.
 *
 * Falls back to `-c resolve` for 0.13.0 binaries and to the older
 * `-c print resolve --json` spelling so a bundled 0.12.0 binary keeps working.
 */
function callResolve(address: AliasAddress, cwd: string): ResolveResult | null {
  const resolveWords =
    address.words[0]?.startsWith('-') ? ['--', ...address.words] : address.words;
  const argSets: string[][] = [
    ['--only-resolve', '--scope', scopeArg(address.scope), ...resolveWords],
    ['-c', 'resolve', '--scope', scopeArg(address.scope), ...resolveWords],
    ['-c', 'print', 'resolve', '--json', '--scope', scopeArg(address.scope), ...address.words],
  ];
  for (const args of argSets) {
    let stdout: string;
    try {
      const result = spawnSync('byk', args, {
        cwd,
        env: { ...process.env, [pathEnvKey()]: buildPath() },
        encoding: 'utf-8',
        timeout: 15000,
        windowsHide: true,
      });
      if (result.error || result.status !== 0) continue;
      stdout = result.stdout;
    } catch {
      continue;
    }

    try {
      return JSON.parse(stdout) as ResolveResult;
    } catch {
      // not JSON — try the next spelling
    }
  }
  return null;
}

/** CJK ideograph blocks — mirrors `CJK_IDEOGRAPH_RANGES` in Rust. */
const CJK_IDEOGRAPH_RANGES: ReadonlyArray<readonly [number, number]> = [
  [0x3400, 0x4DBF],   // Extension A
  [0x4E00, 0x9FFF],   // Unified Ideographs
  [0xF900, 0xFAFF],   // Compatibility Ideographs
  [0x20000, 0x2A6DF], // Extension B
  [0x2A700, 0x2B73F], // Extension C
  [0x2B740, 0x2B81F], // Extension D
  [0x2B820, 0x2CEAF], // Extension E
  [0x2CEB0, 0x2EBEF], // Extension F
  [0x2EBF0, 0x2EE5F], // Extension I
  [0x2F800, 0x2FA1F], // Compatibility Ideographs Supplement
  [0x30000, 0x3134F], // Extension G
  [0x31350, 0x323AF], // Extension H
];

/** Mirror of `validate_filename`: empty, or letters/digits/`-`/`_`/CJK only. */
function validateStem(stem: string): boolean {
  if (stem === '') return true;
  if (stem.includes('.')) return false;
  for (const ch of stem) {
    const code = ch.codePointAt(0) ?? 0;
    if (code < 0x80 && /[A-Za-z0-9_-]/.test(ch)) continue;
    if (CJK_IDEOGRAPH_RANGES.some(([low, high]) => code >= low && code <= high)) continue;
    return false;
  }
  return true;
}

/**
 * The `--scope` file key for the file behind `uri` — `stem`, or `.` for the
 * anonymous `.byk.json`.
 *
 * Derived from the filename, never from a byk process. The key is a pure
 * function of the name (`build_file_key` in Rust is the same rule), so asking
 * the CLI for it only made a missing binary fatal — including for run-direct,
 * whose whole point is to work without the CLI.
 *
 * Every task runs with its cwd set to the file's directory, so the plain stem
 * (or `.`) is enough for `--scope` to find the file there.
 *
 * Filename rules are mirrored rather than delegated: `validate_filename`
 * decides what the CLI can load, and the Problems panel still reports invalid
 * names through `-c check --json`. Here the same rule only decides whether the
 * editor can address the file at all.
 */
function aliasFileKey(uri: vscode.Uri): string | null {
  const name = path.basename(uri.fsPath);
  const suffix = '.byk.json';
  const stem = name.endsWith(suffix) ? name.slice(0, -suffix.length) : null;

  if (stem === null || !validateStem(stem)) {
    vscode.window.showErrorMessage(`Not a valid .byk.json file: ${name}`);
    return null;
  }
  return stem || '.';
}

/** Read `--mode` as a valid mode, ignoring anything unrecognised. */
function readMode(value: unknown): AliasMode {
  return value === 'interactive' || value === 'silent' || value === 'normal'
    ? value
    : 'normal';
}

/** Extract a runnable command or direct-exec argv (+ optional cwd/mode) from a raw config value. */
function rawValueToCommand(
  value: unknown,
): { command?: string; argv?: string[]; sequence?: string[]; cwd?: string; mode: AliasMode } | null {
  if (typeof value === 'string') {
    return value.trim() ? { command: value, mode: 'normal' } : null;
  }
  const sequence = sequenceArrayPaths(value);
  if (sequence) {
    return { sequence, mode: 'normal' };
  }
  const argv = execArrayArgv(value);
  if (argv) {
    return { argv, mode: 'normal' };
  }
  const arrayCmd = commandArrayText(value);
  if (arrayCmd !== null) {
    return arrayCmd.trim() ? { command: arrayCmd, mode: 'normal' } : null;
  }
  if (typeof value === 'object' && value !== null && !Array.isArray(value) && '--cmd' in value) {
    const v = value as Record<string, unknown>;
    const cwd = typeof v['--cwd'] === 'string' && v['--cwd'].trim() ? v['--cwd'] : undefined;
    const mode = readMode(v['--mode']);
    const cmdSequence = sequenceArrayPaths(v['--cmd']);
    if (cmdSequence) {
      return { sequence: cmdSequence, cwd, mode };
    }
    const cmdArgv = execArrayArgv(v['--cmd']);
    if (cmdArgv) {
      return { argv: cmdArgv, cwd, mode };
    }
    const cmd = commandValueText(v['--cmd']);
    if (!cmd) return null;
    return { command: cmd, cwd, mode };
  }
  return null;
}

/** Execute a fully-resolved command as a VS Code task — no byk process involved. */
function executeDirectCommand(command: string, cwd: string, paths: string[], taskName: string) {
  let envPath = buildPath();
  if (paths.length > 0) {
    envPath = paths.join(path.delimiter) + path.delimiter + envPath;
  }

  const options: vscode.ShellExecutionOptions = {
    cwd,
    env: { [pathEnvKey()]: envPath },
  };

  // PowerShell treats @ as the splat operator — escape every @ with a backtick.
  const shellPath = vscode.env.shell || '';
  const isPowerShell = /powershell|pwsh/i.test(shellPath);
  const cmd = isPowerShell ? command.replace(/@/g, '`@') : command;

  const task = new vscode.Task(
    { type: 'byk' },
    vscode.TaskScope.Workspace,
    taskName,
    'byk',
    new vscode.ShellExecution(cmd, options),
  );
  task.presentationOptions = {
    echo: true,
    focus: true,
    reveal: vscode.TaskRevealKind.Always,
    panel: vscode.TaskPanelKind.Shared,
    showReuseMessage: true,
  };
  vscode.tasks.executeTask(task);
}

/** Execute a direct-exec argv as a VS Code process task — no shell, no byk process. */
function executeDirectArgv(argv: string[], cwd: string, paths: string[], taskName: string) {
  let envPath = buildPath();
  if (paths.length > 0) {
    envPath = paths.join(path.delimiter) + path.delimiter + envPath;
  }

  const options: vscode.ProcessExecutionOptions = {
    cwd,
    env: { [pathEnvKey()]: envPath },
  };

  const task = new vscode.Task(
    { type: 'byk' },
    vscode.TaskScope.Workspace,
    taskName,
    'byk',
    new vscode.ProcessExecution(argv[0], argv.slice(1), options),
  );
  task.presentationOptions = {
    echo: true,
    focus: true,
    reveal: vscode.TaskRevealKind.Always,
    panel: vscode.TaskPanelKind.Shared,
    showReuseMessage: true,
  };
  vscode.tasks.executeTask(task);
}

/**
 * Run the alias under the cursor WITHOUT going through byk for execution.
 * Calls `byk --only-resolve` (read-only, exits immediately) to get the
 * resolved command, then executes it directly — so byk.exe is never resident
 * while the alias runs. This avoids the Windows file lock that blocks an
 * alias from rebuilding byk.exe itself.
 *
 * Interactive aliases fall back to `byk --scope file key`; when the byk
 * binary predates the resolve request — or is missing entirely — it falls back
 * to running the raw config value. Nothing about this path waits on a byk
 * process.
 */
function runAliasDirect(address: AliasAddress, rawValue: unknown, configDir: string) {
  // Without a binary there is nothing to ask: skip the spawn and go straight
  // to the raw config value, which is the whole point of "run direct".
  const hasBinary = resolvedBinary() !== null;
  const resolved = hasBinary ? callResolve(address, configDir) : null;

  if (resolved) {
    if (Array.isArray(resolved.sequence)) {
      // Sequence aliases cannot run directly: hand them to byk.
      runAliasTask(address, configDir);
      return;
    }
    if (resolvedMode(resolved) === 'interactive') {
      vscode.window.showInformationMessage(`"${addressText(address)}" 需要交互输入，改用 byk 执行`);
      runAliasTask(address, configDir);
      return;
    }
    const taskName = `${addressText(address)} (direct)`;
    if (Array.isArray(resolved.argv) && resolved.argv.length > 0) {
      executeDirectArgv(
        resolved.argv,
        resolved.cwd || configDir,
        resolved.paths ?? [],
        taskName,
      );
    } else {
      executeDirectCommand(
        resolved.command ?? '',
        resolved.cwd || configDir,
        resolved.paths ?? [],
        taskName,
      );
    }
    return;
  }

  // resolve unavailable — fall back to the raw value from the config file.
  const raw = rawValueToCommand(rawValue);
  if (!raw) {
    vscode.window.showErrorMessage(
      hasBinary
        ? `无法解析别名 "${addressText(address)}"，且 byk 不支持 resolve`
        : `无法解析别名 "${addressText(address)}"：未找到 byk 二进制`,
    );
    return;
  }
  if (raw.sequence) {
    if (!hasBinary) {
      vscode.window.showErrorMessage(
        `"${addressText(address)}" 是顺序执行别名，只能由 byk 执行，但未找到 byk 二进制`,
      );
      return;
    }
    runAliasTask(address, configDir);
    return;
  }
  if (raw.mode === 'interactive') {
    if (!hasBinary) {
      vscode.window.showErrorMessage(
        `"${addressText(address)}" 是交互别名，只能由 byk 执行，但未找到 byk 二进制`,
      );
      return;
    }
    runAliasTask(address, configDir);
    return;
  }

  vscode.window.showWarningMessage(
    hasBinary
      ? 'byk resolve 不可用，直接运行原始命令（未做变量/占位符解析）'
      : '未找到 byk 二进制，直接运行原始命令（未做变量/占位符解析）',
  );
  const rawCwd = raw.cwd ? path.resolve(configDir, resolveTilde(raw.cwd)) : configDir;
  const taskName = `${addressText(address)} (direct)`;
  if (raw.argv) {
    executeDirectArgv(raw.argv, rawCwd, [], taskName);
  } else if (raw.command) {
    executeDirectCommand(raw.command, rawCwd, [], taskName);
  }
}

// ── Diagnostics ────────────────────────────────────────────────────

let outputChannel: vscode.OutputChannel | undefined;

function getOutputChannel(): vscode.OutputChannel {
  if (!outputChannel) outputChannel = vscode.window.createOutputChannel('BYK');
  return outputChannel;
}

/**
 * Print the resolved search order and the binary it lands on.
 * The only trustworthy answer to "which byk am I running" — a terminal's
 * `byk --version` reflects the terminal's PATH, not the one handed to tasks.
 */
function showBinaryReport(): void {
  const channel = getOutputChannel();
  const { priorityPaths, rejected, source } = binarySettings();
  const bundled = bundledDir();
  const priorityKeys = new Set(priorityPaths.filter(isDirectory).map(dirKey));

  channel.appendLine('BYK — binary resolution');
  channel.appendLine('');
  channel.appendLine(`  byk.secondarySource  ${source}`);
  channel.appendLine(`  platform             ${process.platform}-${process.arch}`);
  channel.appendLine('');
  channel.appendLine('  search order (top wins):');

  const entries = binaryDirs().map((dir) => ({
    dir,
    hasBinary: fs.existsSync(path.join(dir, BINARY_NAME)),
    tier: dirKey(dir) === dirKey(bundled)
      ? 'bundled '
      : priorityKeys.has(dirKey(dir))
        ? 'priority'
        : 'system  ',
  }));

  let resolved: string | null = null;
  let squashed = 0;

  const flushSquashed = () => {
    if (squashed === 0) return;
    channel.appendLine(`     … ${squashed} more PATH ${squashed === 1 ? 'directory' : 'directories'} without ${BINARY_NAME}`);
    squashed = 0;
  };

  for (const entry of entries) {
    if (entry.hasBinary && !resolved) resolved = path.join(entry.dir, BINARY_NAME);
    // PATH is long and mostly noise — only show the entries that can supply byk.
    if (entry.tier === 'system  ' && !entry.hasBinary) {
      squashed++;
      continue;
    }
    flushSquashed();
    channel.appendLine(`     [${entry.tier}] ${entry.dir}${entry.hasBinary ? '  ✓' : ''}`);
  }
  flushSquashed();

  if (rejected.length > 0) {
    channel.appendLine('');
    channel.appendLine('  ignored (not an absolute path):');
    for (const entry of rejected) channel.appendLine(`   - ${entry}`);
  }

  channel.appendLine('');
  if (resolved) {
    channel.appendLine(`  → ${resolved}`);
    const version = spawnSync(resolved, ['--version'], {
      encoding: 'utf-8',
      timeout: 5000,
      windowsHide: true,
    });
    const text = (version.stdout || version.stderr || '').trim();
    channel.appendLine(`    ${text || '(failed to run --version)'}`);
  } else {
    channel.appendLine(`  → no ${BINARY_NAME} found in any directory above`);
    channel.appendLine('    add the directory holding your byk to byk.priorityPaths');
  }

  channel.appendLine('');
  channel.show(true);
}

export function activate(context: vscode.ExtensionContext) {
  extPath = context.extensionPath;

  // Register task provider so VS Code recognizes the 'byk' task type
  context.subscriptions.push(
    vscode.tasks.registerTaskProvider('byk', bykTaskProvider),
  );

  // Register path completion for --cwd values
  context.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(
      [{ pattern: '**/*.byk.json' }],
      bykCompletionProvider,
      '/',
      '$',
      '{',
    ),
  );

  // --- Problems panel ---

  diagnostics = vscode.languages.createDiagnosticCollection('byk');
  context.subscriptions.push(diagnostics);

  const refreshDirOf = (uri: vscode.Uri, delay = 0) => {
    if (hasBykFileSuffix(uri.fsPath)) {
      scheduleCheck(path.dirname(uri.fsPath), delay);
    }
  };

  // The CLI scan is not recursive: cover the workspace roots and one
  // directory per alias file, or nested projects would stay unchecked
  // until their first save.
  const scanWorkspaceDirs = async () => {
    const roots = new Set<string>();
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      roots.add(folder.uri.fsPath);
    }
    try {
      const files = await vscode.workspace.findFiles('**/*.byk.json', '**/node_modules/**');
      for (const uri of files) roots.add(path.dirname(uri.fsPath));
    } catch {
      // No workspace: the folder roots above are all there is.
    }
    for (const root of roots) scheduleCheck(root);
  };
  void scanWorkspaceDirs();

  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((document) => refreshDirOf(document.uri)),
    vscode.workspace.onDidChangeWorkspaceFolders((event) => {
      for (const folder of event.removed) {
        const removed = folder.uri.fsPath;
        for (const root of [...checkRoots]) {
          if (root !== removed && !root.startsWith(removed + path.sep)) continue;
          const timer = checkTimers.get(root);
          if (timer) clearTimeout(timer);
          checkTimers.delete(root);
          checkRuns.delete(root);
          checkRoots.delete(root);
          checkByRoot.delete(root);
        }
      }
      renderDiagnostics();
      if (event.added.length > 0) void scanWorkspaceDirs();
    }),
    vscode.workspace.onDidChangeConfiguration((event) => {
      // priorityPaths / secondarySource can point at a different binary.
      if (!event.affectsConfiguration('byk')) return;
      checkByRoot.clear();
      renderDiagnostics();
      for (const root of checkRoots) scheduleCheck(root);
    }),
  );

  const bykFileWatcher = vscode.workspace.createFileSystemWatcher('**/*.byk.json');
  bykFileWatcher.onDidCreate((uri) => refreshDirOf(uri, 300));
  bykFileWatcher.onDidChange((uri) => refreshDirOf(uri, 300));
  bykFileWatcher.onDidDelete((uri) => refreshDirOf(uri, 300));
  context.subscriptions.push(bykFileWatcher);

  // --- Commands ---

  // Right-click: precisely run the alias under the cursor (byk --scope file key)
  context.subscriptions.push(
    vscode.commands.registerCommand('byk.runAtCursor', () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;

      // This command executes through byk, so a missing binary is the answer —
      // say so instead of launching a task that fails with "command not found".
      if (resolvedBinary() === null) {
        vscode.window.showErrorMessage(
          `未找到 ${BINARY_NAME} 二进制，无法用 byk 执行。可在命令面板执行「查看当前使用的 byk」检查搜索顺序，或改用「独立运行别名」。`,
        );
        return;
      }

      const document = editor.document;
      const filename = path.basename(document.fileName);
      const fileKey = aliasFileKey(document.uri);
      if (!fileKey) return;

      const cwd = path.dirname(document.fileName);
      const lineNumber = editor.selection.active.line;
      const colNumber = editor.selection.active.character;

      let config: Record<string, unknown>;
      try {
        config = JSON.parse(document.getText());
      } catch {
        vscode.window.showErrorMessage(`Failed to parse ${filename}`);
        return;
      }

      const hit = getAliasAtCursor(config, document, lineNumber, colNumber, fileKey);
      if (!hit) {
        vscode.window.showInformationMessage('当前行没有可执行的别名');
        return;
      }

      runAliasTask(hit, cwd);
    }),
  );

  // Right-click: run the alias under the cursor directly (bypass byk execution)
  context.subscriptions.push(
    vscode.commands.registerCommand('byk.runDirect', () => {
      const editor = vscode.window.activeTextEditor;
      if (!editor) return;

      const document = editor.document;
      const filename = path.basename(document.fileName);
      const fileKey = aliasFileKey(document.uri);
      if (!fileKey) return;

      const cwd = path.dirname(document.fileName);
      const lineNumber = editor.selection.active.line;
      const colNumber = editor.selection.active.character;

      let config: Record<string, unknown>;
      try {
        config = JSON.parse(document.getText());
      } catch {
        vscode.window.showErrorMessage(`Failed to parse ${filename}`);
        return;
      }

      const hit = getAliasAtCursor(config, document, lineNumber, colNumber, fileKey);
      if (!hit) {
        vscode.window.showInformationMessage('当前行没有可执行的别名');
        return;
      }

      runAliasDirect(hit, hit.value, cwd);
    }),
  );

  // Command palette: report which byk binary the extension actually resolves
  context.subscriptions.push(
    vscode.commands.registerCommand('byk.showBinary', () => {
      showBinaryReport();
    }),
  );

  // Right-click "Choose Alias…": show QuickPick with all aliases from this file
  context.subscriptions.push(
    vscode.commands.registerCommand('byk.runScript', async (uri?: vscode.Uri) => {
      let fileUri = uri;
      if (!fileUri) {
        const editor = vscode.window.activeTextEditor;
        if (editor && hasBykFileSuffix(editor.document.fileName)) {
          fileUri = editor.document.uri;
        }
      }
      if (!fileUri) {
        vscode.window.showErrorMessage('No .byk.json file found');
        return;
      }

      if (resolvedBinary() === null) {
        vscode.window.showErrorMessage(
          `未找到 ${BINARY_NAME} 二进制，无法用 byk 执行。可在命令面板执行「查看当前使用的 byk」检查搜索顺序，或改用「独立运行别名」。`,
        );
        return;
      }

      const filename = path.basename(fileUri.fsPath);
      const fileKey = aliasFileKey(fileUri);
      if (!fileKey) return;

      let config: Record<string, unknown>;
      try {
        config = JSON.parse(fs.readFileSync(fileUri.fsPath, 'utf-8'));
      } catch (err) {
        vscode.window.showErrorMessage(`Failed to parse ${filename}: ${(err as Error).message}`);
        return;
      }

      const aliases = flattenAliases(config, fileKey);
      if (aliases.length === 0) {
        vscode.window.showInformationMessage('No aliases found');
        return;
      }

      const picker = vscode.window.createQuickPick<vscode.QuickPickItem & AliasAddress>();
      picker.placeholder = 'Search or select an alias to run…';
      picker.matchOnDescription = true;
      picker.items = aliases.map((a) => ({
        label: a.label,
        description: a.description,
        scope: a.scope,
        words: a.words,
      }));
      picker.show();

      const selected = await new Promise<(vscode.QuickPickItem & AliasAddress) | undefined>((resolve) => {
        picker.onDidAccept(() => resolve(picker.selectedItems[0] as vscode.QuickPickItem & AliasAddress));
        picker.onDidHide(() => resolve(undefined));
      });
      picker.dispose();

      if (!selected) return;

      runAliasTask(selected, path.dirname(fileUri.fsPath));
    }),
  );
}

export function deactivate() {
  for (const timer of checkTimers.values()) clearTimeout(timer);
  checkTimers.clear();
}