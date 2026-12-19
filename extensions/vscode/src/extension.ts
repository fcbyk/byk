import * as vscode from 'vscode';
import * as path from 'path';
import * as fs from 'fs';
import { spawn, spawnSync } from 'child_process';
import { isMap, isPair, isScalar, parse as parseYaml, parseDocument } from 'yaml';

// ── Helpers ────────────────────────────────────────────────────────

function isGroup(value: unknown): boolean {
  return typeof value === 'object' && value !== null && !Array.isArray(value) && !('_cmd' in value);
}

/** Join a valid command array into one shell string; null when invalid. */
function commandArrayText(value: unknown): string | null {
  if (!Array.isArray(value) || value.length === 0) return null;
  if (!value.every((item): item is string => typeof item === 'string')) return null;
  return value.join(' ');
}

/** Text of a command value: a plain string or a valid command array. */
function commandValueText(value: unknown): string | null {
  if (typeof value === 'string') return value.trim() ? value : null;
  const joined = commandArrayText(value);
  return joined && joined.trim() ? joined : null;
}

/** Text of a `_desc` value: a plain string, or a `{ zh, en }` object for the editor language. */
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
 * file is decided by `byk file <address> path`, so invalid names still
 * reach `check` and show up in the Problems panel.
 */
function hasBykFileSuffix(filename: string): boolean {
  return filename.endsWith('.byk.yml');
}

function hasRedHatYamlExtension(): boolean {
  return vscode.extensions.getExtension('redhat.vscode-yaml') !== undefined;
}

/** Parse an alias file as YAML; null when invalid or not a mapping. */
function parseAliasObject(text: string): Record<string, unknown> | null {
  try {
    const value: unknown = parseYaml(text);
    if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
    return value as Record<string, unknown>;
  } catch {
    return null;
  }
}

// ── Alias lookup ───────────────────────────────────────────────────

/** An alias addressed by a `--scope` file key plus space-separated words. */
interface AliasAddress {
  /** The file key for `--scope`, e.g. `work@run` or `work@` for `.byk.yml`. */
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

/** Human-readable form of an address, e.g. `work@run dev build`. */
function addressText(address: AliasAddress): string {
  return `${address.scope} ${address.words.join(' ')}`;
}

/**
 * Flatten all runnable aliases in a single .byk.yml file.
 * Skips all _‑prefixed system reserved fields (_cwd, _mode, etc.).
 * @param scope  The file key for `--scope`, e.g. "work@run" or "work@"
 */
function flattenAliases(
  obj: Record<string, unknown>,
  scope: string,
  prefix: string[] = [],
): AliasItem[] {
  const items: AliasItem[] = [];
  for (const [key, value] of Object.entries(obj)) {
    // Skip system reserved fields (all _‑prefixed keys)
    if (key.startsWith('_')) continue;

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
    } else if (typeof value === 'object' && value !== null && !Array.isArray(value) && '_cmd' in value) {
      // Object‑mode alias: { _cmd, _cwd?, _mode?, _desc? }
      const v = value as Record<string, unknown>;
      const cmd = commandValueText(v._cmd) ?? '';
      const desc = descriptionText(v._desc);
      const parts = desc ? [desc] : [cmd];
      if (v._cwd) parts.push(`cwd:${v._cwd}`);
      const mode = readMode(v._mode);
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
  // If cursor is on a system field (e.g. "build._cmd"), resolve to parent.
  let execPath = bestPath;

  if (bestPath.startsWith('_')) return null; // root‑level system field

  if (bestPath.includes('._')) {
    const parts = bestPath.split('.');
    while (parts.length > 0 && parts[parts.length - 1].startsWith('_')) {
      parts.pop();
    }
    if (parts.length === 0) return null;
    execPath = parts.join('.');
  }

  const value = resolvePath(config, execPath);
  const address = { scope: fileKey, words: execPath.split('.') };
  if (typeof value === 'string') return { ...address, value };
  if (commandArrayText(value) !== null) return { ...address, value };
  if (typeof value === 'object' && value !== null && !Array.isArray(value) && '_cmd' in value) return { ...address, value };
  return null; // group — not executable
}

// ── Key Position Map ───────────────────────────────────────────────
function findKeyPositions(document: vscode.TextDocument): Map<string, vscode.Range> {
  const map = new Map<string, vscode.Range>();
  let doc: ReturnType<typeof parseDocument>;
  try {
    doc = parseDocument(document.getText());
  } catch {
    return map;
  }

  const visit = (node: unknown, prefix: string[]): void => {
    if (!isMap(node)) return;
    for (const pair of node.items) {
      if (!isPair(pair) || !isScalar(pair.key)) continue;
      const key = String(pair.key.value);
      const path = [...prefix, key];
      const range = pair.key.range;
      if (range) {
        const start = document.positionAt(range[0]);
        const end = document.positionAt(range[1] ?? range[0] + key.length);
        map.set(path.join('.'), new vscode.Range(start, end));
      }
      visit(pair.value, path);
    }
  };
  visit(doc.contents, []);
  return map;
}

// ── _cwd / _paths Path Completion ──────────────────────────────────

interface ScalarSpan {
  valueStart: number;
  valueEnd: number;
  quoted: '"' | "'" | null;
}

/** Locate a YAML scalar value starting at or after `start` on a line. */
function scalarSpanAt(line: string, start: number): ScalarSpan | null {
  let i = start;
  while (i < line.length && (line[i] === ' ' || line[i] === '\t')) i++;
  if (i >= line.length || line[i] === '#') return null;
  const first = line[i];
  if (first === '"' || first === "'") {
    let end = i + 1;
    while (end < line.length) {
      if (first === '"' && line[end] === '\\') {
        end += 2;
        continue;
      }
      if (line[end] === first) {
        if (first === "'" && line[end + 1] === "'") {
          end += 2;
          continue;
        }
        return { valueStart: i + 1, valueEnd: end, quoted: first };
      }
      end++;
    }
    return { valueStart: i + 1, valueEnd: line.length, quoted: first };
  }
  let end = line.length;
  for (let j = i; j < line.length; j++) {
    if (line[j] === '#' && (j === i || line[j - 1] === ' ' || line[j - 1] === '\t')) {
      end = j;
      break;
    }
  }
  while (end > i && /\s/.test(line[end - 1])) end--;
  return { valueStart: i, valueEnd: end, quoted: null };
}

function cursorInScalar(line: string, character: number, span: ScalarSpan): boolean {
  return character >= span.valueStart && character <= span.valueEnd;
}

/** Return whether the cursor sits inside a `_cwd` scalar value. */
function isInCwdValue(
  document: vscode.TextDocument,
  position: vscode.Position,
): { valueStart: number; line: string } | null {
  const line = document.lineAt(position.line).text;
  const m = line.match(/^(\s*(?:-\s+)?)(?:["']?)_cwd(?:["']?)\s*:\s*/);
  if (!m) return null;
  const span = scalarSpanAt(line, m[0].length);
  if (!span || !cursorInScalar(line, position.character, span)) return null;
  return { valueStart: span.valueStart, line };
}

/** Value start for a scalar inside a flow `_paths: [...]` array on this line. */
function flowPathsValueStart(line: string, character: number): number | null {
  const m = line.match(/(?:^|[\s{,])(?:["']?)_paths(?:["']?)\s*:\s*\[/);
  if (!m || m.index === undefined) return null;
  const open = m.index + m[0].length - 1;
  if (character <= open) return null;

  let quote: '"' | "'" | null = null;
  let elemStart = open + 1;
  for (let i = open + 1; i < character; i++) {
    const ch = line[i];
    if (quote) {
      if (quote === '"' && ch === '\\') {
        i++;
        continue;
      }
      if (ch === quote) {
        if (quote === "'" && line[i + 1] === "'") {
          i++;
          continue;
        }
        quote = null;
      }
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (ch === ',') {
      elemStart = i + 1;
      continue;
    }
    if (ch === ']') return null;
  }

  const lead = line.slice(elemStart).match(/^\s*/)?.[0].length ?? 0;
  const rawStart = elemStart + lead;
  if (rawStart >= line.length) return null;
  const first = line[rawStart];
  if (first === '"' || first === "'") {
    let end = rawStart + 1;
    while (end < line.length) {
      if (first === '"' && line[end] === '\\') {
        end += 2;
        continue;
      }
      if (line[end] === first) {
        if (first === "'" && line[end + 1] === "'") {
          end += 2;
          continue;
        }
        break;
      }
      end++;
    }
    if (character < rawStart + 1 || character > end) return null;
    return rawStart + 1;
  }
  const plainEnd = line.slice(rawStart).search(/[,\]]/);
  const valueEnd = plainEnd === -1 ? line.length : rawStart + plainEnd;
  if (character < rawStart || character > valueEnd) return null;
  return rawStart;
}

/** Value start for a block-sequence item under a `_paths:` key. */
function blockPathsValueStart(
  document: vscode.TextDocument,
  position: vscode.Position,
): number | null {
  const line = document.lineAt(position.line).text;
  const item = line.match(/^(\s*)-\s+/);
  if (!item) return null;
  const dashIndent = item[1].length;
  const span = scalarSpanAt(line, item[0].length);
  if (!span || !cursorInScalar(line, position.character, span)) return null;

  for (let i = position.line - 1; i >= 0; i--) {
    const prev = document.lineAt(i).text;
    const trimmed = prev.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const indent = prev.match(/^\s*/)?.[0].length ?? 0;
    if (indent > dashIndent) continue;
    if (indent === dashIndent && /^\s*-\s/.test(prev)) continue;
    if (/^\s*(?:["']?)_paths(?:["']?)\s*:\s*(?:#.*)?$/.test(prev)) return span.valueStart;
    return null;
  }
  return null;
}

/** Return whether the cursor sits inside a `_paths` array string item. */
function isInPathsValue(
  document: vscode.TextDocument,
  position: vscode.Position,
): { valueStart: number; line: string } | null {
  const line = document.lineAt(position.line).text;
  const flowStart = flowPathsValueStart(line, position.character);
  if (flowStart !== null) return { valueStart: flowStart, line };
  const blockStart = blockPathsValueStart(document, position);
  if (blockStart !== null) return { valueStart: blockStart, line };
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

  // _cwd / _paths point at arbitrary directories, so this is a plain
  // filesystem listing; alias-file enumeration comes from `file --list`.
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
  { name: 'work_dir', description: '调用 byk 时的目录，不受 `_cwd` 影响' },
  { name: 'file_dir', description: '当前别名文件所在目录' },
  {
    name: 'file_stem',
    description: '当前别名文件自身的主名（`tool.byk.yml` → `tool`，匿名文件用 `@`），可直接拼进任意字段',
  },
  {
    name: 'deps_dir',
    description: '当前别名文件的专属依赖目录（`<文件目录>/.byk_deps/<文件名>`，匿名文件用 `@`）；byk 不创建也不安装',
  },
  {
    name: 'deps_pip_bin',
    description: '专属目录里 venv 的 `bin`（Windows 是 `Scripts`），可直接放进 `_paths`',
  },
  {
    name: 'deps_npm_bin',
    description: '专属目录里的 `node_modules/.bin`，可直接放进 `_paths`',
  },
  {
    name: 'cwd_node_bin',
    description: '别名工作目录下的 `node_modules/.bin`；只在 `_paths` 中按 `_cwd` 解析',
  },
  { name: 'python', description: '跨平台 Python 命令名：Unix 是 `python3`，Windows 是 `python`' },
  {
    name: 'py_venv_init',
    description: '在 `${deps_dir}/.venv` 建 venv 的成品命令（路径已按目标 shell 加引号），写进 `_cmd`',
  },
  {
    name: 'init_deps',
    description: '建专属目录并在 `.byk_deps` 容器写 `.gitignore`（内容 `*`）的成品命令，幂等、可反复执行，写进 `_cmd`',
  },
];

const BUILTIN_NAMES = new Set(BUILTIN_VARIABLES.map((variable) => variable.name));

/** Alias argument placeholders — fixed meaning, not declarable through `_var`. */
const ARGUMENT_PLACEHOLDERS: ReadonlyArray<{ name: string; description: string }> = [
  { name: 'args', description: '所有原始参数；不消耗参数位置' },
  {
    name: '...args',
    description: '剩余参数：去掉已被其他占位符消耗的位置；不消耗参数位置',
  },
];

/** Names the CLI refuses to declare in `_var`; they would shadow placeholders. */
const RESERVED_VARIABLE_NAMES = new Set(['args']);

/** Read the file's root `_var` keys from the YAML syntax tree. */
function collectDeclaredVariables(document: vscode.TextDocument): string[] {
  const text = document.getText();
  if (!text.includes('_var')) return [];
  let doc: ReturnType<typeof parseDocument>;
  try {
    doc = parseDocument(text);
  } catch {
    return [];
  }
  if (!isMap(doc.contents)) return [];

  const names = new Set<string>();
  for (const pair of doc.contents.items) {
    if (!isPair(pair) || !isScalar(pair.key) || String(pair.key.value) !== '_var') continue;
    if (!isMap(pair.value)) continue;
    for (const varPair of pair.value.items) {
      if (!isPair(varPair) || !isScalar(varPair.key)) continue;
      const name = String(varPair.key.value);
      if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(name) && !RESERVED_VARIABLE_NAMES.has(name)) {
        names.add(name);
      }
    }
  }
  return [...names];
}

/** True when the cursor sits inside a YAML comment on the given line. */
function isInYamlComment(line: string, character: number): boolean {
  let quote: '"' | "'" | null = null;
  for (let i = 0; i < character; i++) {
    const ch = line[i];
    if (quote) {
      if (quote === '"' && ch === '\\') {
        i++;
        continue;
      }
      if (ch === quote) {
        if (quote === "'" && line[i + 1] === "'") {
          i++;
          continue;
        }
        quote = null;
      }
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === '#' && (i === 0 || line[i - 1] === ' ' || line[i - 1] === '\t')) {
      return true;
    }
  }
  return false;
}

/**
 * Complete `${...}` names after the user types `$` or `${`.
 *
 * Candidates are the file's `_var` declarations (custom first, shadowing
 * built-ins of the same name), the built-in directory variables, and the
 * `${args}` / `${...args}` argument placeholders. Shell variables like
 * `$HOME` simply filter down to no items.
 */
function resolveVariableCompletions(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.CompletionItem[] | undefined {
  const line = document.lineAt(position.line).text;
  if (isInYamlComment(line, position.character)) return undefined;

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
        : '自定义变量（`_var`）',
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

interface MetadataField {
  name: string;
  type: string;
  description: string;
}

/** File-level `_` fields interpreted at the root of an alias file. */
const FILE_METADATA_FIELDS: ReadonlyArray<MetadataField> = [
  {
    name: '_cwd',
    type: 'string',
    description:
      '文件级工作目录，所有未单独指定 `_cwd` 的子别名自动继承。支持 `~`，相对路径以别名文件所在目录为基准；写 `${work_dir}` 可回到调用 byk 时的目录。',
  },
  {
    name: '_mode',
    type: "'normal' | 'interactive' | 'silent'",
    description:
      '文件级执行方式，子别名自动继承，默认 `normal`：`normal` 打印提示行后直接执行，`interactive` 逐项确认后执行，`silent` 不打印 byk 自己的提示行。',
  },
  {
    name: '_paths',
    type: 'string[]',
    description:
      '文件级 PATH 目录列表，前置到 PATH 环境变量，子别名自动继承；子级写自己的 `_paths` 会整体覆盖。支持 `~`、相对路径与 `${...}` 变量。',
  },
  {
    name: '_private',
    type: 'boolean',
    description:
      '为 `true` 时整份文件不进入合并空间，只能通过 `byk --scope <文件key> ...` 精确调用；子别名自动继承，默认 `false`。',
  },
  {
    name: '_clone',
    type: 'boolean',
    description:
      '为 `false` 时整份文件不进入 `clone` 的副本；子别名自动继承，写 `true` 可重新暴露。默认 `true`，只影响 clone。',
  },
  {
    name: '_var',
    type: 'Record<string, string | PlatformMap>',
    description:
      '文件级变量，与内置变量合并为一张表，扫描期一次性替换文件内所有字符串值（YAML key 不动）。同名时覆盖内置变量；值可为字符串或平台映射。',
  },
];

/** `_` fields interpreted on an alias or group object. */
const ALIAS_METADATA_FIELDS: ReadonlyArray<MetadataField> = [
  {
    name: '_cmd',
    type: 'string | string[]',
    description:
      '执行命令（可选）：字符串，或字符串数组（按一个空格拼接成单个命令）。含 `_cmd` 的对象是别名叶子节点，不要再混写普通子别名。',
  },
  {
    name: '_cwd',
    type: 'string',
    description:
      '工作目录，覆盖继承的 `_cwd`。支持 `~`，相对路径以别名文件所在目录为基准；写 `${work_dir}` 可回到调用 byk 时的目录。',
  },
  {
    name: '_mode',
    type: "'normal' | 'interactive' | 'silent'",
    description:
      '执行方式，覆盖继承的 `_mode`，默认 `normal`：`normal` 直接执行，`interactive` 交互确认后执行，`silent` 不打印 byk 自己的提示行。',
  },
  {
    name: '_desc',
    type: 'string | { zh?: string; en?: string }',
    description:
      '描述文本，在帮助/仪表盘中替代命令显示。字符串中英文共用，或写 `{ zh, en }` 按界面语言取用。仅对当前别名生效，不可继承。',
  },
  {
    name: '_paths',
    type: 'string[]',
    description:
      'PATH 目录列表，整体覆盖继承的 `_paths`（不合并）；空数组 `[]` 表示清空。支持 `~`、相对路径与 `${...}` 变量。',
  },
  {
    name: '_private',
    type: 'boolean',
    description:
      '为 `true` 时该别名/分组不进入合并空间，只能精确调用；子级自动继承，写 `false` 可重新暴露。默认 `false`。',
  },
  {
    name: '_clone',
    type: 'boolean',
    description:
      '为 `false` 时不进入 `clone` 的副本；子级自动继承，写 `true` 可重新暴露。默认 `true`，只影响 clone。',
  },
  {
    name: '_recursive',
    type: 'boolean',
    description:
      '为 `true` 时允许该别名在调用链上重复进入（刻意自调用），仅对当前别名生效，不可继承，默认 `false`。',
  },
];

interface MetadataValue {
  value: string;
  detail: string;
  description: string;
}

const METADATA_VALUES: Record<string, ReadonlyArray<MetadataValue>> = {
  _mode: [
    { value: 'normal', detail: '默认', description: '打印提示行后直接执行。' },
    {
      value: 'interactive',
      detail: '交互确认',
      description: '逐项提示占位符并确认后执行，适合有副作用的命令。',
    },
    {
      value: 'silent',
      detail: '静默提示行',
      description: '不打印 byk 自己的提示行；不会跳过任何交互确认。',
    },
  ],
  _private: [
    {
      value: 'true',
      detail: '私有',
      description: '不进入合并空间，只能通过 `--scope` 精确调用。',
    },
    { value: 'false', detail: '公开', description: '进入合并空间（默认）。' },
  ],
  _clone: [
    { value: 'true', detail: '可复制', description: '进入 `clone` 的副本（默认）。' },
    { value: 'false', detail: '不复制', description: '不进入 `clone` 的副本。' },
  ],
  _recursive: [
    {
      value: 'true',
      detail: '允许重入',
      description: '允许该别名在调用链上重复进入（刻意自调用）。',
    },
    { value: 'false', detail: '禁止重入', description: '禁止调用链上重复进入（默认）。' },
  ],
};

const PLATFORM_KEYS: ReadonlyArray<{ name: string; description: string }> = [
  { name: 'linux-x86_64', description: 'Linux x86_64' },
  { name: 'linux-arm64', description: 'Linux ARM64' },
  { name: 'darwin-x86_64', description: 'macOS Intel（x86_64）' },
  { name: 'darwin-arm64', description: 'macOS Apple Silicon（arm64）' },
  { name: 'windows-x64', description: 'Windows x64' },
];

/** True when the current line sits inside a `|` / `>` block scalar started above it. */
function isInsideBlockScalar(
  document: vscode.TextDocument,
  lineNumber: number,
  indent: number,
): boolean {
  for (let i = lineNumber - 1; i >= 0; i--) {
    const text = document.lineAt(i).text;
    if (!text.trim()) continue;
    const prevIndent = text.match(/^\s*/)?.[0].length ?? 0;
    if (prevIndent >= indent) continue;
    const withoutComment = text.replace(/\s+#.*$/, '').trimEnd();
    return /(?:^|[:\-])\s*[|>](?:[1-9][+-]?|[+-][1-9]?)?$/.test(withoutComment);
  }
  return false;
}

/** Key name of a sibling mapping line at the same indentation; null otherwise. */
function keyNameFromSiblingLine(
  text: string,
  indent: number,
  hasDash: boolean,
): string | null {
  if ((text.match(/^\s*/)?.[0].length ?? 0) !== indent) return null;
  let rest = text.slice(indent);
  if (hasDash) {
    const dashMatch = /^-\s+/.exec(rest);
    if (!dashMatch) return null;
    rest = rest.slice(dashMatch[0].length);
  } else if (/^-(?:\s|$)/.test(rest)) {
    return null;
  }
  if (rest.startsWith('#')) return null;
  const quoted = /^(["'])(.*?)\1\s*:/.exec(rest);
  if (quoted) return quoted[2];
  const keyMatch = /^([^\s:#]+)\s*:/.exec(rest);
  return keyMatch ? keyMatch[1] : null;
}

/** Keys already written in the same mapping block (siblings of the current line). */
function collectSiblingKeys(
  document: vscode.TextDocument,
  lineNumber: number,
  indent: number,
  hasDash: boolean,
): Set<string> {
  const keys = new Set<string>();
  const scan = (step: 1 | -1): void => {
    for (let i = lineNumber + step; i >= 0 && i < document.lineCount; i += step) {
      const text = document.lineAt(i).text;
      const trimmed = text.trim();
      if (!trimmed || trimmed.startsWith('#')) continue;
      if (trimmed === '---' || trimmed === '...') break;
      const lineIndent = text.match(/^\s*/)?.[0].length ?? 0;
      if (lineIndent < indent) break;
      if (lineIndent > indent) continue;
      const key = keyNameFromSiblingLine(text, indent, hasDash);
      if (key) keys.add(key);
    }
  };
  scan(-1);
  scan(1);
  return keys;
}

/**
 * Complete `_` metadata keys while the user types a key at the start of a line.
 *
 * YAML parses a bare `_` on its own line as a plain scalar continuation of the
 * previous key, so the schema server cannot offer property completions here.
 * File-root keys expose only the file-level fields; nested mappings expose the
 * alias/group fields.
 */
function resolveMetadataKeyCompletions(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.CompletionItem[] | undefined {
  const line = document.lineAt(position.line).text;
  if (isInYamlComment(line, position.character)) return undefined;

  const before = line.substring(0, position.character);
  const match = /^(\s*)(-\s+)?(_[A-Za-z0-9_]*)$/.exec(before);
  if (!match) return undefined;

  const indent = match[1].length;
  const dash = match[2] ?? '';
  const typed = match[3];
  const keyStart = indent + dash.length;

  const suffix = line.substring(position.character);
  const rest = /^[A-Za-z0-9_-]*/.exec(suffix)?.[0] ?? '';
  const afterKey = suffix.substring(rest.length);
  if (!/^(?:\s*:.*|\s*(?:#.*)?)$/.test(afterKey)) return undefined;
  if (isInsideBlockScalar(document, position.line, indent)) return undefined;

  const keyEnd = position.character + rest.length;
  const colonAlreadyPresent = /^\s*:/.test(afterKey);
  const isFileLevel = indent === 0 && dash === '';
  const existing = collectSiblingKeys(document, position.line, indent, dash !== '');

  const fields = (isFileLevel ? FILE_METADATA_FIELDS : ALIAS_METADATA_FIELDS).filter(
    (field) => field.name.startsWith(typed) && !existing.has(field.name),
  );
  if (fields.length === 0) return undefined;

  return fields.map((field, index) => {
    const item = new vscode.CompletionItem(field.name, vscode.CompletionItemKind.Property);
    item.detail = field.type;
    item.documentation = new vscode.MarkdownString(field.description);
    item.filterText = field.name;
    item.insertText = colonAlreadyPresent ? field.name : `${field.name}: `;
    item.range = new vscode.Range(position.line, keyStart, position.line, keyEnd);
    item.sortText = `0${index}${field.name}`;
    item.preselect = index === 0;
    return item;
  });
}

function parseMappingKeyLine(text: string): { indent: number; key: string } | null {
  if (/^\s*-(?:\s|$)/.test(text)) return null;
  const match = /^(\s*)([^\s:#]+)\s*:/.exec(text);
  if (!match) return null;
  return { indent: match[1].length, key: match[2] };
}

/** Nearest mapping key above `lineNumber` with strictly smaller indentation. */
function findEnclosingKey(
  document: vscode.TextDocument,
  lineNumber: number,
  indent: number,
): { line: number; indent: number; key: string } | null {
  for (let i = lineNumber - 1; i >= 0; i--) {
    const text = document.lineAt(i).text;
    const trimmed = text.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    if (trimmed === '---' || trimmed === '...') return null;
    const lineIndent = text.match(/^\s*/)?.[0].length ?? 0;
    if (lineIndent >= indent) continue;
    const info = parseMappingKeyLine(text);
    if (!info) return null;
    return { ...info, line: i };
  }
  return null;
}

/** True at the third level of `_var: -> VAR: -> platform:`. */
function isInVarPlatformMap(
  document: vscode.TextDocument,
  lineNumber: number,
  indent: number,
): boolean {
  if (indent <= 0) return false;
  const parent = findEnclosingKey(document, lineNumber, indent);
  if (!parent) return false;
  const grandparent = findEnclosingKey(document, parent.line, parent.indent);
  return grandparent !== null && grandparent.indent === 0 && grandparent.key === '_var';
}

function resolvePlatformKeyCompletions(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.CompletionItem[] | undefined {
  const line = document.lineAt(position.line).text;
  if (isInYamlComment(line, position.character)) return undefined;

  const before = line.substring(0, position.character);
  const match = /^(\s+)([A-Za-z0-9_-]*)$/.exec(before);
  if (!match) return undefined;
  const indent = match[1].length;
  const typed = match[2];
  if (isInsideBlockScalar(document, position.line, indent)) return undefined;
  if (!isInVarPlatformMap(document, position.line, indent)) return undefined;

  const suffix = line.substring(position.character);
  const rest = /^[A-Za-z0-9_-]*/.exec(suffix)?.[0] ?? '';
  const afterKey = suffix.substring(rest.length);
  if (!/^(?:\s*:.*|\s*(?:#.*)?)$/.test(afterKey)) return undefined;

  const keyStart = indent;
  const keyEnd = position.character + rest.length;
  const colonAlreadyPresent = /^\s*:/.test(afterKey);
  const existing = collectSiblingKeys(document, position.line, indent, false);
  const fields = PLATFORM_KEYS.filter(
    (field) => field.name.startsWith(typed) && !existing.has(field.name),
  );
  if (fields.length === 0) return undefined;

  return fields.map((field, index) => {
    const item = new vscode.CompletionItem(field.name, vscode.CompletionItemKind.Property);
    item.detail = field.description;
    item.documentation = new vscode.MarkdownString(
      `\`_var\` 平台映射键：${field.description}。缺少当前平台时该变量视为未定义。`,
    );
    item.filterText = field.name;
    item.insertText = colonAlreadyPresent ? field.name : `${field.name}: `;
    item.range = new vscode.Range(position.line, keyStart, position.line, keyEnd);
    item.sortText = `0${index}${field.name}`;
    item.preselect = index === 0;
    return item;
  });
}

function resolveMetadataValueCompletions(
  document: vscode.TextDocument,
  position: vscode.Position,
  onlyWithoutSpace = false,
): vscode.CompletionItem[] | undefined {
  const line = document.lineAt(position.line).text;
  if (isInYamlComment(line, position.character)) return undefined;

  const keyMatch = /^(\s*)(-\s+)?([A-Za-z0-9_-]+)\s*:/.exec(line);
  if (!keyMatch) return undefined;
  const indent = keyMatch[1].length;
  const dash = keyMatch[2] ?? '';
  const key = keyMatch[3];
  const colonIndex = keyMatch[0].length - 1;
  if (position.character < colonIndex + 1) return undefined;

  const isFileLevel = indent === 0 && dash === '';
  const field = (isFileLevel ? FILE_METADATA_FIELDS : ALIAS_METADATA_FIELDS).find(
    (candidate) => candidate.name === key,
  );
  if (!field) return undefined;
  const candidates = METADATA_VALUES[key];
  if (!candidates) return undefined;
  if (isInsideBlockScalar(document, position.line, indent)) return undefined;

  const afterColon = line.slice(colonIndex + 1);
  const whitespace = /^[ \t]*/.exec(afterColon)?.[0] ?? '';
  const valueStart = colonIndex + 1 + whitespace.length;
  if (position.character < valueStart) return undefined;

  const typed = line.slice(valueStart, position.character);
  if (!/^[A-Za-z0-9_-]*$/.test(typed)) return undefined;
  const suffix = line.slice(position.character);
  const rest = /^[A-Za-z0-9_-]*/.exec(suffix)?.[0] ?? '';
  const afterValue = suffix.slice(rest.length);
  if (!/^\s*(?:#.*)?$/.test(afterValue)) return undefined;

  const valueEnd = position.character + rest.length;
  const needsLeadingSpace = whitespace.length === 0;
  if (onlyWithoutSpace && !needsLeadingSpace) return undefined;
  const values = candidates.filter((candidate) => candidate.value.startsWith(typed));
  if (values.length === 0) return undefined;

  return values.map((candidate, index) => {
    const item = new vscode.CompletionItem(
      candidate.value,
      vscode.CompletionItemKind.EnumMember,
    );
    item.detail = candidate.detail;
    item.documentation = new vscode.MarkdownString(candidate.description);
    item.filterText = candidate.value;
    item.insertText = needsLeadingSpace ? ` ${candidate.value}` : candidate.value;
    item.range = new vscode.Range(position.line, valueStart, position.line, valueEnd);
    item.sortText = `0${index}${candidate.value}`;
    item.preselect = index === 0;
    return item;
  });
}

const bykCompletionProvider: vscode.CompletionItemProvider = {
  provideCompletionItems(document, position) {
    const yamlExtension = hasRedHatYamlExtension();
    if (!yamlExtension) {
      const metadata = resolveMetadataKeyCompletions(document, position);
      if (metadata) return metadata;

      const platformKeys = resolvePlatformKeyCompletions(document, position);
      if (platformKeys) return platformKeys;
    }

    const metadataValues = resolveMetadataValueCompletions(
      document,
      position,
      yamlExtension,
    );
    if (metadataValues) return metadataValues;

    const variables = resolveVariableCompletions(document, position);
    if (variables) return variables;

    const fileDir = path.dirname(document.uri.fsPath);

    // Check _cwd (single string value)
    const cwd = isInCwdValue(document, position);
    if (cwd) {
      const partialPath = cwd.line.substring(cwd.valueStart, position.character);
      return resolvePathCompletions(partialPath, fileDir, cwd.valueStart, position);
    }

    // Check _paths (array string element)
    const paths = isInPathsValue(document, position);
    if (paths) {
      const partialPath = paths.line.substring(paths.valueStart, position.character);
      return resolvePathCompletions(partialPath, fileDir, paths.valueStart, position);
    }

    return undefined;
  },
};

function resolveMetadataHover(
  document: vscode.TextDocument,
  position: vscode.Position,
): vscode.Hover | undefined {
  const line = document.lineAt(position.line).text;
  if (isInYamlComment(line, position.character)) return undefined;

  const match = /^(\s*)(-\s+)?(_[A-Za-z0-9_-]*)(\s*:.*)$/.exec(line);
  if (!match) return undefined;

  const indent = match[1].length;
  const dash = match[2] ?? '';
  const key = match[3];
  const keyStart = indent + dash.length;
  const keyEnd = keyStart + key.length;
  if (position.character < keyStart || position.character > keyEnd) return undefined;
  if (!/^\s*:/.test(match[4])) return undefined;
  if (isInsideBlockScalar(document, position.line, indent)) return undefined;

  const isFileLevel = indent === 0 && dash === '';
  const field = (isFileLevel ? FILE_METADATA_FIELDS : ALIAS_METADATA_FIELDS).find(
    (candidate) => candidate.name === key,
  );
  if (!field) return undefined;

  const markdown = new vscode.MarkdownString();
  markdown.appendMarkdown(`**${field.name}** \`${field.type}\`\n\n${field.description}`);
  return new vscode.Hover(
    markdown,
    new vscode.Range(position.line, keyStart, position.line, keyEnd),
  );
}

const bykHoverProvider: vscode.HoverProvider = {
  provideHover(document, position) {
    return resolveMetadataHover(document, position);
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

/** Expand ~ to the user's home directory (kept for _cwd resolution). */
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
// `byk -c check --json` scans the working directory and the alias
// dir — the same two places the CLI reads — and returns scan problems
// as JSON. The scan is not recursive, so results are kept per directory
// and merged by file: two directories that both scan the alias dir
// report the same items.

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

/** Call `byk -c check --json` in `root` and parse the JSON. Null on any failure. */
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
      child = spawn('byk', ['-c', 'check', '--json'], {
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
    // A CLI without the `check` request exits 1 with a message on stderr;
    // this feature is absent, not broken, so stay silent.
    child.stderr?.resume();
    child.on('error', () => { clearTimeout(timer); finish(null); });
    child.on('close', (code) => {
      clearTimeout(timer);
      if (code !== 0) {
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
  const command = ['byk', '--scope', address.scope, ...address.words].join(' ');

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
  command: string;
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

/** Call `byk print resolve --json --scope <file> <key>` and parse the JSON. */
function callResolve(address: AliasAddress, cwd: string): ResolveResult | null {
  let stdout: string;
  try {
    const result = spawnSync(
      'byk',
      ['print', 'resolve', '--json', '--scope', address.scope, ...address.words],
      {
        cwd,
        env: { ...process.env, [pathEnvKey()]: buildPath() },
        encoding: 'utf-8',
        timeout: 15000,
        windowsHide: true,
      },
    );
    if (result.error || result.status !== 0) return null;
    stdout = result.stdout;
  } catch {
    return null;
  }

  try {
    return JSON.parse(stdout) as ResolveResult;
  } catch {
    return null;
  }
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
 * The `work@file` address prefix for the file behind `uri` — `work@stem`, or
 * `work@` for the anonymous `.byk.yml`.
 *
 * Derived from the filename, never from a byk process. The key is a pure
 * function of the name (`build_file_key` in Rust is the same rule), so asking
 * the CLI for it only made a missing binary fatal — including for run-direct,
 * whose whole point is to work without the CLI.
 *
 * `work@` is enough because every task runs with its cwd set to the file's
 * directory; that directory is the work domain, so the file is found there
 * even when it also lives in the alias directory.
 *
 * Filename rules are mirrored rather than delegated: `validate_filename`
 * decides what the CLI can load, and the Problems panel still reports invalid
 * names through `-c check --json`. Here the same rule only decides whether the
 * editor can address the file at all.
 */
function aliasFileKey(uri: vscode.Uri): string | null {
  const name = path.basename(uri.fsPath);
  const suffix = '.byk.yml';
  const stem = name.endsWith(suffix) ? name.slice(0, -suffix.length) : null;

  if (stem === null || !validateStem(stem)) {
    vscode.window.showErrorMessage(`Not a valid .byk.yml file: ${name}`);
    return null;
  }
  return stem ? `work@${stem}` : 'work@';
}

/** Read `_mode` as a valid mode, ignoring anything unrecognised. */
function readMode(value: unknown): AliasMode {
  return value === 'interactive' || value === 'silent' || value === 'normal'
    ? value
    : 'normal';
}

/** Extract a runnable command (+ optional cwd/mode) from a raw config value. */
function rawValueToCommand(
  value: unknown,
): { command: string; cwd?: string; mode: AliasMode } | null {
  if (typeof value === 'string') {
    return value.trim() ? { command: value, mode: 'normal' } : null;
  }
  const arrayCmd = commandArrayText(value);
  if (arrayCmd !== null) {
    return arrayCmd.trim() ? { command: arrayCmd, mode: 'normal' } : null;
  }
  if (typeof value === 'object' && value !== null && !Array.isArray(value) && '_cmd' in value) {
    const v = value as Record<string, unknown>;
    const cmd = commandValueText(v._cmd);
    if (!cmd) return null;
    return {
      command: cmd,
      cwd: typeof v._cwd === 'string' && v._cwd.trim() ? v._cwd : undefined,
      mode: readMode(v._mode),
    };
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

/**
 * Run the alias under the cursor WITHOUT going through byk for execution.
 * Calls `byk print resolve --json` (read-only, exits immediately) to get the
 * resolved command, then executes it directly — so byk.exe is never resident
 * while the alias runs. This avoids the Windows file lock that blocks an
 * alias from rebuilding byk.exe itself.
 *
 * Interactive aliases fall back to `byk --scope work@file key`; when the byk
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
    if (resolvedMode(resolved) === 'interactive') {
      vscode.window.showInformationMessage(`"${addressText(address)}" 需要交互输入，改用 byk 执行`);
      runAliasTask(address, configDir);
      return;
    }
    executeDirectCommand(
      resolved.command,
      resolved.cwd || configDir,
      resolved.paths ?? [],
      `${addressText(address)} (direct)`,
    );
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
  executeDirectCommand(raw.command, rawCwd, [], `${addressText(address)} (direct)`);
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

  // Register path completion for _cwd values
  context.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(
      [{ pattern: '**/*.byk.yml' }, { pattern: '**/byk.tap.json' }],
      bykCompletionProvider,
      '/',
      '$',
      '{',
      '_',
      ':',
      '-',
    ),
  );

  // Red Hat YAML already shows schema descriptions for both file names; our
  // hover is a fallback only when no YAML language extension is installed.
  if (!hasRedHatYamlExtension()) {
    context.subscriptions.push(
      vscode.languages.registerHoverProvider(
        [{ pattern: '**/*.byk.yml' }],
        bykHoverProvider,
      ),
    );
  }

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
      const files = await vscode.workspace.findFiles('**/*.byk.yml', '**/node_modules/**');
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

  const bykFileWatcher = vscode.workspace.createFileSystemWatcher('**/*.byk.yml');
  bykFileWatcher.onDidCreate((uri) => refreshDirOf(uri, 300));
  bykFileWatcher.onDidChange((uri) => refreshDirOf(uri, 300));
  bykFileWatcher.onDidDelete((uri) => refreshDirOf(uri, 300));
  context.subscriptions.push(bykFileWatcher);

  // --- Commands ---

  // Right-click: precisely run the alias under the cursor (byk --scope work@file key)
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

      const config = parseAliasObject(document.getText());
      if (!config) {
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

      const config = parseAliasObject(document.getText());
      if (!config) {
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
        vscode.window.showErrorMessage('No .byk.yml file found');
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

      const config = parseAliasObject(fs.readFileSync(fileUri.fsPath, 'utf-8'));
      if (!config) {
        vscode.window.showErrorMessage(`Failed to parse ${filename}`);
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