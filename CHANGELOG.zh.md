## 未发布

### 破坏性变更

- **`--scope` 必须带值、`-h` 末尾改为三行简提示**：裸 `byk --scope`（或 `--scope` 后直接跟选项）不再打印用法页，改为 stderr 报 `missing <TAP | PATH> after --scope`（中文 `--scope 后缺少 <TAP | 路径>`）并退出 1；中文界面的选项占位符同步本地化（`-c <命令>`、`--scope <TAP | 路径>`、`-l, --list [数量]`）；`-h` 不再铺 `Tap:` / `路径:` 表，末尾统一为三行提示（`使用 byk -c tap 查看已注册的tap。`、``--scope选项后的相对路径必须以 `./` 开头，裸名字表示一个tap。`` 与 `每个命令自行说明参数：byk -c <命令> -h。`）
- **帮助页合并且 `-c` 必须带值**：`-h` 与裸 `byk` 合并为一页，依次展示两条对齐的用法（`byk [选项] ...` 与缩进对齐的 `byk -c [命令] ...`）、`选项:`、`命令:`（内置命令表）、`别名:` 与末尾 `byk -c <命令> -h` 提示；裸 `byk -c` 不再显示该清单，改为 stderr 报 `missing <COMMAND> after -c`（中文 `-c 后缺少 <命令>`）并退出 1（未知内置命令报错改指向 `byk -h`）

- **`check` 检查范围**：裸 `byk -c check`（含 `check --json`）改为只检查已注册的 tap 别名文件，不再默认扫当前目录；传入目录路径则检查该目录下所有 `*.byk.json`（`byk -c check <目录>`、`byk -c check .`，可加 `--json`）。两种模式都不递归、只读、有问题退出 1；目录不存在或不是目录同样退出 1
- **只有 tap 进合并空间**：当前目录里的别名文件不再自动合并——只有 `byk -c tap` 注册过的文件才进合并空间；未注册的文件只能用 `--scope` 显式写 `./` 路径调用
- **`--scope` 裸名字按 tap 寻址**：不含 `.` 和 `/` 的裸名字查 tap 注册表，不回退相对路径——没有这个 tap 时报 `No tap named <名称>`，本地恰好有同名 `.byk.json` 时附带 `./` 写法提示；相对路径必须以 `./` 开头
- **只保留当前目录一个别名空间**：移除 `alias` 域、全局 `~/.byk/alias` 目录与 `work@` 前缀——只扫描当前目录的 `*.byk.json`；`--scope` 直接写别名文件路径（或 `.` 指匿名 `.byk.json`），`work@NAME` 被拒绝，`--only-resolve` 不再拆分点号地址（`aaa.bbb.ccc`），运行提示行显示 `(<别名文件绝对路径>).aaa.bbb`，`--scope` 页面用 `Paths:` 列出 `<name>`、`.`、`<dir>/` 与 `/abs/path/<name>`
- **自定义文件域**：`domains` 设置移除，旧配置里的 `domains` 键被忽略但在 `byk.config.json` 中原样保留；`check --json` 移除 `configWarnings`
- **`file` 内置命令**：整个 `byk -c file` 内置命令被移除——`init`、`destroy`、`clear`、`set`、`remove`、`json`、`path`、`rename`、`clone`、`merge` 全部删除（链接文件与 `tap:` 来源前缀随之消失）；别名文件直接手写或用编辑器维护，单文件调用用 `--scope`
- **`--clone` 属性**：别名文件的 `--clone` 复制标记被移除——复制时不再过滤任何内容
- **`net` 配置与网络请求**：`net` 模块与 `byk -c config` 的 `net` 分组被移除——byk 不再发起任何网络请求
- **`curl` 内置命令**：移除 `byk -c curl <参数...>`——直接运行系统 `curl`
- **`hash` 内置命令**：移除 `byk -c hash <参数...>`——别名完整性哈希锁（锁文件、`lock` 配置字段与 `-h` 里的 `Hash:` 行）一并删除
- **`paths` 内置命令**：移除 `byk -c paths`——`CLI Home` / `Config` 位置报告、`--json` 形态与 `alias-files` 子命令一并删除；配置文件仍在 `~/.byk/cli/byk.config.json`
- **`config` 内置命令改为 `lang`**：移除 `byk -c config`（调用报 `Unknown builtin`）；语言设置提升为顶层内置命令——裸 `byk -c lang` 打印当前取值（默认 `auto`），`byk -c lang zh|en|auto` 写入三个枚举值之一（`zh` / `en` / `auto`，默认 `auto`）
- **`list` 内置命令改为全局选项 `--list`**：`byk -c list [数量]` → `byk --list [数量]`（短选项 `-l`）；`list` 内置命令随之移除（`byk -c list` 报 `Unknown builtin`），`--list` 不能与 `-c` 或 `--scope` 同时使用，`-h` 里指向全量清单的提示改为 `byk --list`
- **`resolve` 改为全局选项 `--only-resolve`**：`byk -c resolve [--scope <PATH>] <键> [参数...]` → `byk --only-resolve [--scope <PATH>] <键> [参数...]`（`--scope <PATH>` 也可放在 `--only-resolve` 之前），`resolve` 内置命令随之移除，`byk -c resolve` 报 `Unknown builtin`；输出仍是同一份解析后的 JSON，`--` 仍可寻址以 `-` 开头的 key

### 新功能

- **`-l` 短选项**：`--list` 新增短选项 `-l`——`byk -l [数量]` 与 `byk --list [数量]` 完全等价，`-h` 里显示为 `-l, --list [数量]`，补全带同一描述，与 `-c` / `--scope` 的互斥规则一致
- **`tap` / `untap` 内置命令**：`byk -c tap <名称> <文件>` 把别名文件注册为 tap——名字 → 规范化绝对路径记入 `byk.config.json` 的 `taps` 字段，不复制文件，注册时要求文件存在，同名重新注册即改指向；裸调用 `byk -c tap` 列出 tap（缺失标注），裸调用 `byk -c untap` 改为报错并提示接一个 tap 名（Tab 补全已注册 tap），`byk -c untap <名称>` 注销——见 [Tap](/docs/cli/tap)
- **`--scope <tap | 路径>`**：选项展示为 `--scope <TAP | PATH>`（中文界面为 `--scope <TAP | 路径>`）（"只在单个 tap 或文件里运行别名"），`--scope` 补全在裸名字位置只提供已注册的 tap 名；显式路径（`./`、`../`、绝对路径、`~/`）才补目录与 `*.byk.json` 文件，当前目录条目只在写成 `./` 时出现
- **`--scope <PATH>`**：支持从任意 `.byk.json` 文件运行别名——绝对路径、相对路径或 `~/`；`.byk.json` 后缀可省略，目录（或以 `/` 结尾）取其下的匿名 `.byk.json`；补全对显式路径提供目录（带 `/`）与 `*.byk.json` 文件（zsh 支持 `~/`）；运行提示行使用别名文件绝对路径 `(/abs/path/hello.byk.json).aaa.bbb`
- **命令数组**：编号 `3` 让 `[3, alias.path, ...]` 相对当前别名所在分组按顺序执行其他别名——`dev` 里的 `[3, "lint", "test"]` 展开为 `dev.lint`、`dev.test`；严格相对、不回落文件根，`--only-resolve` 输出展开后的 `sequence` 路径

## v0.13.0 (2026-12-21)

### 破坏性变更

- **别名元信息字段**：元信息字段从 `$` 改为 `--` 名称——`$cmd` → `--cmd`、`$cwd` → `--cwd`、`$mode` → `--mode`、`$desc` → `--desc`、`$private` → `--private`、`$clone` → `--clone`、`$recursive` → `--recursive`、`$paths` → `--paths`、`$var` → `--var`；其他 `$` 开头的 key 是普通别名，根级 `$schema` 仍被忽略
- **链接文件**：`["ops.byk.json"]` → `"ops.byk.json"`；指向链接的链接按错误处理
- **`config`**：`~/.byk/byk.config.json` → `~/.byk/cli/byk.config.json`；旧文件不再读取
- **内置依赖管理**：移除 `add` / `remove`、`$deps`、`file <目标> deps`、`tap` 命令（`tap.default`、`--tap` / `-t`）与 `byk.tap.json` 脚本条目；依赖自己装，tap 来源改用 `tap:` 前缀——`clone tap:aaa/bb/hello`
- **`shell` → `completion`**：`byk -c shell add completion` → `byk -c completion install`，`shell remove completion` → `completion uninstall`，`print completion <shell>` → `completion <shell>`，`print candidates ...` → `completion candidates -- ...`；旧安装器写的无标记行不再识别，升级后重跑 `byk -c completion install`
- **`print` → 内置命令**：`print resolve` → `resolve`，`print check` → `check`，`print alias` → `list`，`print paths` → `paths`，补全请求 → `completion`；`check --json` 有问题时退出 1，`list` 接可选数量且不支持 `--json`，`paths <名字>` → `byk -c file <目标> path`
- **`resolve`**：始终输出 JSON——文本形态与 `--json` 移除；`--` 结束选项解析——`byk -c resolve -- --json`

### 新功能

- **`i18n`**: 界面语言可在中文与英文之间切换，`--desc` 可分别提供两种语言
- **`hash`**: 可选的 SHA-256 完整性哈希锁，保护非 `work` 别名文件与域配置不被篡改
- **命令数组**：`--cmd` 与简写叶子值可以写成数组，首位可选模式——`0` 把其余字符串拼成一条 shell 命令，`1` 直接执行 `[1, program, args...]`（不经 shell），`2` 按顺序执行本文件内的 `[2, alias.path, ...]` 别名；不写模式默认 `0`
- **依赖变量**：新增 `${py_venv_init}` / `${init_deps}`（创建 venv 与依赖目录的成品命令）与 `${file_stem}`（文件自己的 stem）；`${deps_dir}` / `${deps_pip_bin}` / `${deps_npm_bin}` / `${python}` 照旧
- **`skill`**：`byk -c skill` 安装或打印内嵌的 agent skill——`stdout` 打印，`--force` 覆盖非 byk 生成的文件
- **`paths alias-files`**：`byk -c paths alias-files` 列出当前目录扫描到的别名文件，`--json` 输出 `key → path` 映射
- **`-c` 前缀**：`-c` 后可用唯一前缀指定内置命令——`byk -c p` → `paths`；有歧义时列出匹配项
- **短横线别名**：普通别名 key 可以以 `-` 开头；`--` 结束 CLI 选项解析——`byk -- -deploy`
- **交互确认**：最终确认改为按单个 `y`/`n` 键，不再需要回车——`y` 立即执行，`n` 取消，其他按键提示后继续等待
- **`curl`**: `byk -c curl <参数...>` 按 byk 的代理设置运行系统 curl

### 问题修复

- **提示文案**：`file` 帮助会标出断开的符号链接，错误提示给出完整 `byk -c file ...` 命令；`merge`、远程加载、`check`、`config`、`tap` 与 `hash` 锁的提示按实际状态描述
- **`file set`**: 非法 key 报 key 错误，不再当成未知选项
- **补全**：生成的补全块在 byk 缺失、过旧或会话中被删除时静默失败；fish 改用管道 `source`
- **交互模式**：`${args}` 在确认前询问参数；无占位符的命令只显示一次预览

## v0.12.0 (2026-12-12)

### 破坏性变更

- **`file add`**: 移除——`byk file alias@ops add ./hello.py` → 用 `set` 登记别名，并在 `$deps.files` 里自行声明副本
- **`clone`**: 移除 `-d` / `--deps`——`byk file alias@ops clone <来源> -d` → 先 `clone <来源>`，再 `byk -c file alias@ops deps install`
- **`$deps.files[].owner`**: 移除——删掉该字段；条目不再随别名 key 删除，也不随 `merge` 搬运
- **`tap`**: `aaa/bb` 现在是 GitHub 上的 `aaa/byk-bb`、落在 `~/.byk/tap/aaa/byk-bb`，显示仍是 `aaa/bb`；账本移除，`byk-*` 扫到什么就是装了什么，钉住的 ref 记在 checkout 的 `byk.ref`，不叫 `byk-*` 的仓库要给出地址：`byk -c tap add aaa/bb <git-url>`
- **`-V` / `--version`**: 版本简写改大写——`byk -v` → `byk -V`
- **`file` 目标拆分**: `byk file config` → `byk -c config`，`byk file tap ...` → `byk -c tap ...`，`byk file shell ...` → `byk -c shell ...`；`byk -c file` 只改别名文件
- **全局路由**: 内置命令只从 `-c` 进——`byk file ...` → `byk -c file ...`，`byk print ...` → `byk -c print ...`，`byk add ...` → `byk -c add ...`，`byk remove ...` → `byk -c remove ...`；帮助页的 `Command or Aliases:` 收成 `Aliases:`，升级后重跑 `byk -c shell add completion`

### 新功能

- **`add` / `remove`**: 一步装好或撤销一个 tap 别名文件——`byk -c add` 把 `user_repo_key.byk.json` 写进别名域、clone 索引条目、跑 `deps install`，并记进 `~/.byk/add.json`；`byk -c remove` 只删这本账里记过的文件，连带依赖
- **`add --scripts`**: 把脚本写成 `scripts_<key>.byk.json`，脚本本体、`files` 与 pip/npm 包当场装好；`byk -c remove scripts/<key>` 与之对称
- **`tap.default`**: 默认 tap 仓库是设置项，没有内置值——单 key 经 curl 读它的索引，本地装了就用它作答，取不到才回退本地索引
- **`byk.tap.json`**: 字符串值以 `.py` / `.js` / `.mjs` / `.cjs` 结尾时是脚本条目，按 `add --scripts` 的同一套解析生成别名文件，`clone --tap` / `merge --tap` / `byk -c add` 都认
- **补全**: zsh 下叶子命令以 `${args}` / `${...args}` 结尾时按目标命令补——`byk hello <TAB>` 等同 `git branch <TAB>`
- **`-c`**: 显式运行一个内置命令——`byk -c print paths`；`byk -c` 列出内置命令表，名字不命中报 `Unknown builtin` 而不回落到别名
- **`-h` / `print alias`**: 合并空间为空时不再打别名表——帮助页停在选项

### 问题修复

- **合并空间**: 同一份文件被扫成多个身份时只合并一次，不再报 `multiple sources #clash`
- **补全**: zsh 在启动文件没跑过 `compinit` 时自己初始化补全系统

## v0.11.0 (2026-12-07)

### 破坏性变更

- **`print`**: 移除 `__api__`、`--paths` 与 `--check`——`byk --paths` → `byk print paths`，`byk --check` → `byk print check`，`byk __api__ <请求>` → `byk print <请求>`。`print` 新增 `resolve` 与补全相关请求；`--json` 改为跟在请求之后。升级后请重跑一次 `byk file shell add completion`。
- **文件作用域**: `byk work@文件.key` / `byk alias@文件.key` → `byk --scope work@文件 key`
- **`file`**: `byk work@文件 命令` / `byk alias@文件 命令` → `byk file work@文件 命令`；`byk config` / `byk shell` → `byk file config` / `byk file shell`。不带点的 `work@文件` 现在只是地址。
- **`special@`**: 移除——设置、tap 仓库与启动文件改由 `file` 管理；`byk special@tap` → `byk file tap`，`s@` 前缀不再存在。
- **`$priority` / 合并空间**: `$priority`、`domains.<名字>.priority`、`set --priority`、`merge.deep` 与 `merge` 设置组移除。所有文件地位平等：分组取并集，同一叶子被多个文件定义时显示 `multiple sources #clash`，裸调用被拒绝，用 `--scope` 指定一份。
- **`config`**: `ui` 组移除，`ui.banner` / `ui.domains` 不再存在；裸 `byk` 与 `byk -h` 打印同一页，banner 常开。

### 新功能

- **`print`**: 给脚本和编辑器的只读报告；`check` 有问题退出 1，`check --json` 恒退出 0。
- **`print alias`**: 列出合并空间里的全部别名；`-h` 的别名清单最多 20 条，其余指向它。
- **`--scope`**: 只在一个文件里执行或列出别名，寻址与合并空间同一套空格写法。
- **`file`**: 内置命令，管别名文件、设置、tap 仓库和启动文件；`-h` 把它和别名一起列出。
- **帮助页**: 裸 `byk` 与 `byk -h` 同一页，命令和别名排进同一张有序表；`Domains:` 移到 `--scope`。
- **补全**: `file` 之后补目标和该目标的命令；`--scope` 之后补文件地址，再只补该文件的 key；`print` 补请求及取值。

## v0.10.0 (2026-12-03)

### 破坏性变更

- **`byk` / `--help`**: 不带参数改为打印仪表盘——banner、域、别名与扫描出的问题；`-h` 只打一段固定的用法文本，看用法从 `byk` → `byk --help`，别名列表移到仪表盘
- **别名寻址**: 合并空间里的嵌套别名改为空格分词（`byk dev.build` → `byk dev build`）；文件作用域仍是 `work@文件.key`，补全按同一规则分区
- **别名参数**: 不含占位符的别名不再追加参数——多写的词直接丢弃；要透传就在模板里写 `${args}` 或 `${...args}`
- **合并空间**: 多个文件同名顶层 key 时，后加载的文件整棵覆盖，不同文件的子节点不再拼进同一个父节点；要恢复逐层合并，设 `special@config set merge.deep true`（默认 `false`）
- **key**: 含空格、`@` 或 `.` 的 key 会被忽略，同时带 `$cmd` 与子键的 object 降级为分组，`--check` 报出完整 key
- **域**: `global@` → `alias@`（缩写 `g@` → `a@`），指向的目录不变，仍是 `~/.byk/alias/`
- **`$deps.base`**: 移除——相对 `src` 按文件所在目录解析，`clone` / `merge` 把它冻结成绝对 URL 或路径；仍带 `base` 的文件按未知字段报错，重新 clone 或把 `src` 改写成绝对地址
- **`$deps.files`**: 每条落点统一为 `<to>/<name>`——`extract` 必须写 `name` 命名目录（`{"extract": true, "to": "opt"}` → `{"extract": true, "to": "opt", "name": "cli"}`），落点重叠直接报错，清单升到版本 2；解压目录被清空后不再自动补装，要重建用 `--force`
- **`$priority`**: 负数不再按 0 处理——负值现在排在默认值之下，`set --priority -1` 也落盘为 `-1`
- **`$paths`**: 不再自动前置任何目录——`${deps_pip_bin}` / `${deps_npm_bin}` / `${cwd_node_bin}` → 自己写进 `$paths`，且 `$paths: []` 现在表示不加任何目录
- **`special@config`**: 设置改为点号地址，文件也变成 `~/.byk/byk.config.json`——`config.json` → `byk.config.json`，`banner` → `ui.banner`，`net-github` → `net.github`；旧文件名与平层键不再读取，改名一次后改写或重新 `set`
- **`$deps` 落点**: 依赖目录改为 `<文件所在目录>/.byk_deps/<文件名>/`（匿名文件是 `.byk_deps/@/`），不再区分全局与本地——`~/.byk/deps/global@x`、`<目录>/.byk/deps/work@x` → `<文件目录>/.byk_deps/x`，`link` 目标也限制为 `*.byk.json`；重装一次依赖
- **别名元数据**: `$description` → `$desc`；`set` / `add` 的 `--description` → `--desc`，`--unset description` → `--unset desc`

### 新功能

- **`$deps.files`**: 条目可写 `owner` 指向顶层别名 key——`remove` 删掉该 key 时连带删条目与本地文件（不重新下载），`clone` 剪掉 key 时一并剪掉，`merge` 把 key 与条目当一个整体搬运
- **文件域**: `special@config set --new domains.<名字>.path <路径>` 把已有目录登记成文件域，之后用 `<域名>@<文件名>` 调用；`domains.<名字>.merge` 与 `.priority` 决定它是否参与裸调用、以及域内默认优先级
- **`merge`**: 新增文件命令，把另一个别名文件的顶层别名并入当前文件——同名 key 保留不动，文件级字段跟着每个节点下沉，`$deps` 条目去重后追加
- **`add`**: 新增文件命令，把本地脚本或远程 URL 一键登记成别名，按后缀识别 Python / Node 并读取脚本内联元数据自动安装依赖
- **`$priority`**: 对象写法 `{ "work": -1, "rest": 0 }` 按文件进入合并空间的身份分别取值——`rest` 覆盖所有文件域，缺键取该身份的默认值
- **`--tap`**: `byk.tap.json` 的 value 可以和字符串指针并存地写成内联别名文件对象，clone 时同样做 `$clone` 过滤与 `src` 冻结；VS Code 扩展也校验该文件并为内联条目补全路径
- **`special@config`**: `list --json` 输出填好默认值的有效设置，`edit` 用 `$VISUAL` / `$EDITOR` 打开设置文件
- **`${python}`**: 新增内置变量，跨平台取 Python 命令名——Unix 是 `python3`、Windows 是 `python`，与 `$deps.pip` 选同一个解释器
- **帮助 / 补全**: `--help` 列出第一 token 能寻址的四类域（`work@`、`alias@`、`special@`、`domain@`），Usage 行是 `[DOMAIN@NAME | ALIAS]`；补全把这些域和别名一起列出，再按一次 TAB 才列该域下的文件

### 问题修复

- **`special@`**: 动词后的 `-h` 显示该动词自己的帮助——用法、选项，`tap add` 还有来源形态——不再被当成参数，补全也会在动词后给出帮助开关

## v0.9.0 (2026-11-26)

### 破坏性变更

- **作用域**: `@` / `@@` / `@@@` 改为 `work@` / `global@` / `special@`（可写唯一前缀 `w@`、`g@`、`s@`）；依赖目录改为 `deps/work@<stem>` 与 `~/.byk/deps/global@<stem>`，需要重装一次依赖
- **文件命令**: 移除 `..` 分隔写法，改为 `byk work@文件 命令`（全局是 `byk global@文件 命令`）；分隔符改成空格，不再和精确别名 `work@文件.key` 混淆
- **文件帮助**: 移除 `help` 命令，改用 `-h` / `--help`；文件命令的帮助现在会在 Usage 上方重复目标 `FilePath`
- **`clone`**: 平台改成来源参数上的前缀（`github:` / `gitee:`），访问 GitHub 的通道改为配置项 `net-github`（`direct` / `ghproxy`）；`clone` 只剩 `--tap` 与 `--deps`

### 新功能

- **`special@` 特殊文件**: 新增第三个文件域，指向别名文件以外的其他任何文件——`special@config` 管设置（`net-github`、`banner` 等），`special@tap` 管 tap 仓库，`special@shell` 管运行 byk 的那个 shell 的启动文件里的补全块。文件名、动词、设置名与候选值、仓库都参与补全。安装脚本不再写补全，只配 `PATH`
- **`$paths`**: 与 `$cwd` / `$mode` 一样可继承，子级写了就整体覆盖，`[]` 回到系统 `PATH`
- **`$deps`**: `base` 是 ghproxy 时，绝对 GitHub 地址（含 Release 资产）同样走代理；终端下显示 curl 原生进度条，非 TTY 保持静默
- **网络**: `BYK_USE_PROXY=false` 强制直连；否则依次跟随 `BYK_PROXY`、已有代理变量与 Windows 系统代理，且只注入 curl 子进程
- **`--paths`**: 新增 `Config:` 一行，指出设置文件的位置
- **completion**: PowerShell 补全注册脚本——`byk __api__ completion powershell`（或 `pwsh`）输出脚本，`special@shell add completion` 把补全块写进 `$PROFILE`（`pwsh` 与 Windows PowerShell 5.1，按父进程识别）；PowerShell 里补全局选项与 byk 自己解释的参数
- **`clone`**: 路径前（或 `--tap` 的 key 前）可以写 `#`，`<ref>` 因此能含 `/`（`github:user/repo@feature/x#tools/release`）；`@<ref>/<path>` 写法保持不变

### 问题修复

- **completion**: bash（含 Git Bash）能补 `work@file` 后面的参数——那里的 `@` 是词分隔符，token 会碎成几块

## v0.8.2 (2026-11-20)

### 新功能

- **`$deps`**: 别名文件可以声明依赖——文件、pip 包与 npm 包——装到该文件自己的专属目录；`@文件..deps install|status|uninstall` 负责管理，`..clone -d` 在克隆后顺手装好
- **`$clone`**: 新增可继承字段，让文件、分组或别名不进入 `..clone` 的副本；本机执行与合并空间不受影响，剔除后为空的 clone 会被拒绝
- **`__api__ expand`**: 新增 `--no-builtins`，只展开文件自己的 `$var`，不注入 `byk_dir` / `work_dir` / `file_dir` / `deps_dir`
- **`..clone` / `..link` / `..init --link`**: 本地裸路径先读字面文件，缺失时再补 `.byk.json`；`.`、`..`、结尾 `/` 与目录名读取目录里的 `.byk.json`；`hello.txt` 这类非法别名名不补后缀
- **`..clone --tap`**: 新增的 GitHub 专用来源，通过 `byk.tap.json` 把 key 解析为别名文件或 URL；完整写法优先读 `~/.byk/tap/` 下的只读本地索引，缺失时回退仓库根目录；只写 `--tap <key>` 时搜索所有本地索引，唯一命中才克隆，目标只路由一跳

## v0.8.1 (2026-11-14)

### 新功能

- **variables**: 新增 `${work_dir}`，展开为调用目录，不受继承的 `$cwd` 影响；内置变量展开后是绝对路径，可直接写进 `$cwd`
- **`__api__ paths`**: JSON 新增 `workdir` 与 `aliasFiles`（先全局后本地，各自按 key 排序；同一目录兼作两种作用域时去重）；标量查询新增 `workdir`，与 `root` / `alias` 并列
- **`__api__ file`**: 只读请求，把文件 key（`@name` / `@@name` / `@` / `@@`）解析为 `{key, scope, path, dir}`，不检查存在性、不读内容、不跟随链接；`--list` 以同形数组返回全部别名文件
- **`__api__ expand`**: 展开任意 JSON 文件中的文件级 `$var` 与内置变量；不校验别名结构、不跟随链接、不执行
- **`__api__`**: 无参清单新增 `version`

### 问题修复

- **`--check`**: 报告非法文件名与断链符号链接；断链仍出现在 `--paths` / `file --list`，`scanned` 改为统计候选 `*.byk.json` 目录项
- **精确执行**: 区分“文件不存在”与“文件存在但无法加载”（附原因与 `byk --check` 提示）；以 `$` 开头的路径段按保留字段拒绝，不再把 `$cmd` / `$cwd` 等元数据当成别名执行
- **help**: 别名带 `$description` 时不再追加解析后的 `$cwd`
- **文件命令**: `..destroy` / `..clear` 的确认提示在终端下正确退格 CJK 字符
- **文件名**: 接受基本区之外的 CJK 表意文字（扩展 A–I 与兼容区），不再只认 U+4E00–U+9FFF

## v0.8.0 (2026-11-13)

### 破坏性变更

- **`$priority`**: 负数不再让文件退出合并空间，一律按 `0` 处理

### 新功能

- **`$private`**: 新增可继承字段，让文件、分组或别名不进入合并空间，精确调用照常可用；取代 `$priority: -1`
- **文件命令**: 别名文件现在自带保留命令，写作 `@文件..命令` / `@@文件..命令`——`init`、`destroy`、`clear`、`set`、`remove`、`json`、`path`、`rename`、`clone`、`link`、`help`，用来创建、编辑、克隆、链接与查看文件本身
- **completion**: 文件作用域 key（`@file` / `@@file`）只在敲下 `@` / `@@` 后出现；空 Tab 现在只列合并别名
- **completion**: 文件 key 现在在 `--with-descriptions` 下附带别名文件路径作为描述；输入 `..` 后可补全文件命令及其选项
- **`--check`**: 诊断报告；文件读取失败、JSON 错误、元数据类型错误与链接问题改为在帮助 banner 中汇总，普通执行不再直接输出
- **`--paths`**: 现在同时输出工作目录，并列出全局别名目录和当前工作目录下的别名文件；只校验文件名，不解析内容
- **`__api__ check`**: 以 JSON 输出扫描诊断，供编辑器插件使用；有问题时退出码仍为 `0`，人读的 `--check` 报告与退出码 `1` 保持不变
- **`-v`**: 可执行文件是符号链接时，安装路径后面追加目标路径
- **`$recursive`**: 新增不可继承字段，允许别名在调用链上重入自身；`BYK_ALLOW_RECURSION=1` 可临时全局放行，超过 32 层的链路则一律拦住

### 问题修复

- **execution**: 自调用别名在链路绕回时即被识别并停下，报错带完整链路（`@dev.build -> @dev.release -> @dev.build`），不再无上限地往下 fork
- **execution**: 替换进命令的值会加引号，含空格、`;`、`*` 或反斜杠的参数到命令里仍是同一个完整参数
- **completion**: 空格之后不再补全嵌套别名，只补第一个词位置

### 性能

- **execution**: `@file.key` / `@@file.key` 只解析目标别名文件，不再扫描并合并所有别名文件
- **`--check` / 补全**: 只需要文件或诊断时，扫描不再构建合并树
- **completion**: `@file.` 只读目标文件补全；文件 key 描述改为只枚举文件名，不再解析所有别名文件

## v0.7.0 (2026-11-08)

### 破坏性变更

- **variables**: 变量语法从 `$name` 改为 `${name}`——裸写的 `$xx` 现在原样交给 shell
- **variables**: `${byk}` 更名为 `${byk_dir}`，移除 `$workdir`，新增的 `${file_dir}` 指向别名文件所在目录
- **`$mode`**: `$interactive` / `$silent` 两个布尔值改为三态 `$mode`（`normal` / `interactive` / `silent`）
- **variables**: 含空白的值不再自动加引号——需要就自己加

### 新功能

- **`$mode`**: `silent` 抑制 byk 的提示行；`interactive` 保留确认环节；可在文件间继承
- **variables**: `$var` 声明可以覆盖内置名称；`\${...}` 原样传给 shell
- **link**: `*.byk.json` 根部为单元素数组时，现在指向另一个别名文件（一层），让配置包能和脚本放在一起
- **`__api__ paths`**: 以 JSON 或纯字符串输出 CLI 目录，供 shell 脚本取用

### 问题修复

- **execution**: 提示行（来源行、解析后的命令）改走 stderr，且 stderr 不是终端时不再输出
- **`$paths`**: 相对条目改为基于配置文件所在目录解析，而非工作目录
- **variables**: 未定义的 `${NAME}` 原样传给 shell，不再被吞掉
- **variables**: 循环引用不再导致无限展开

## v0.6.0 (2026-10-29)

### 破坏性变更

- **commands**: 移除全部内置子命令（`add`、`remove`、`show`）；byk 现在是纯粹的别名执行器
- **plugins**: 移除插件协议与插件的安装、管理
- **cache**: 移除别名缓存；`*.byk.json` 的改动即时生效
- **completion**: 移除公开的 `completion` 子命令；shell 补全改用 `__api__` 接口
- **node / py**: 移除 Node.js（npm/pnpm）与 Python（py-v/uv）的初始化功能

### 新功能

- **`__api__`**: 新增隐藏内置命令 `byk __api__`，用于生成 shell 补全脚本与查询候选
- **`--paths`**: 新增 `--paths` 选项，输出 CLI 主目录与别名目录路径
- **`$var`**: 别名文件现在支持 `$var` 声明，值可按平台（linux/macos/windows）区分

## v0.5.1 (2026-07-13)

### 新功能

- **completion**: 改进上下文相关的 Tab 补全
- **plugins**: 只下载到工作目录的插件不再被持久化
- **install**: 新增流式下载与进度条

### 问题修复

- **plugins**: add 命令保存文件时自动创建父目录
- **scripts**: install.ps1 用兼容 PS 5.1 的空值判断替换 `??` 运算符

## v0.5.0 (2026-07-06)

### 破坏性变更

- **plugins**: py-module → python-m，py-script → python，py-bin → pip-bin
- **plugins**: 所有下载统一为 downloads / download-to-workdir / download-to-alias
- **plugins**: 移除 bin 与 bin-tar 字段，改用带 `[tar]` / `[exe]` 前缀的 downloads

### 新功能

- **plugins**: `pip` 与 `pip-keep` 接受单个字符串，不再只认数组
- **plugins**: `$var` 支持按平台取值
- **plugins**: 插件协议新增 `alias` 字段

### 问题修复

- **Windows**: 修复别名路径显示错误
- **Windows**: 修复别名执行错误

### 测试

- 为基础二进制的可用性新增 e2e 冒烟测试

## v0.4.0 (2026-06-27)

### 破坏性变更

- **plugins**: 从插件协议移除 `pip-e` 字段，从 add 命令移除 `-e` 选项
- **plugins**: 把 `scripts` 字段从 `commands`/`command` 中独立出来
- **add**: 用 @ 语法选取分支，取代 `-b`/`--branch` 选项
- **plugins**: 把 `install.pip` 扁平化为 `pip`，新增 `pip-keep` 用于共享依赖
- **add**: 通过 `$default` 确定性地解析插件键

### 问题修复

- 无论路径前缀如何，py-script 条目都会下载
- venv 中没有 pip（uv 模式）时 `uninstall_plugin` 失败

### 新功能

- **plugins**: 为安装与卸载新增 verbose 过程日志
- **plugins**: 新增 bin 与 bin-tar，支持按平台下载二进制
- **cli**: `-v` 输出新增编译期平台检测
- **plugins**: byk.json 插件协议支持 `$var` 变量替换
- **plugins**: 新增 `command` 字段以支持单命令插件
- **plugins**: 新增相对路径解析，移除 download 字段
- **add**: 新增 `--cdn` 选项，通过 jsDelivr 拉取 GitHub 插件
- **add**: 扩展 `--file`，支持远程 URL
- **show**: 新增 paths 子命令并简化总览
- **add**: 在 py-v 之外新增 uv 支持，用于管理 Python 环境
- **add**: 新增 py-v 功能，生成 Python venv 与 pip 别名

### 重构

- **plugins**: 扁平化 `plugins.pkg.json` 结构，改进插件列表展示

## v0.3.0 (2026-06-23)

### 破坏性变更

- 移除 init/remove py-v，`byk add` 中自动创建 venv (#7)
- 把 `init` 子命令并入 `add`
- 用 `show` 子命令取代 `--info` 选项
- 用原生 Rust 插件发现取代 bykpy，插件协议改为操作驱动的设计
- 移除全局 py 功能，只保留 py-v

### 新功能

- **remove**: 记录已安装的包，新增 `byk remove <key>` 卸载 (#7)
- **alias**: 新增 `$description` 字段，用于别名帮助展示
- **alias**: 别名文件新增 `$paths` 字段，用于前置 `PATH`

### 杂项

- 从外部仓库引入 VS Code 扩展
- 从外部仓库引入可选的 python sdk
- 新增 py-bin、py-script、py-module 示例插件

### 文档

- 新增 sdk 文档
- 新增 CLI 命令、插件系统与插件注册表文档

## v0.2.0 (2026-06-14)

### 新功能

- 新增 init/remove 子命令与零配置启动 (#4)
- 移除 `--info` 的版本检查 (#1)

### 重构

- 简化 `--info`，移除 dashboard
- 改进别名的 cwd 展示
- npm 缓存改为惰性，node-pkgs 不存在时整段跳过

### 问题修复

- bykpy 运行环境不可用时清理过期缓存
- 用 rustyline 取代 stdin 的 read_line，支持中文输入 (#2)

## v0.1.0 (2026-06-10)

首个版本。