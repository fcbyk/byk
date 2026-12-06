## 未发布

### 破坏性变更

- **`__api__` / `--paths` / `--check` → `print`**：隐藏接口移除；`byk print` 成为一等内置命令，子命令只有 `paths`、`check`、`resolve`、`completion`、`candidates`。`byk --paths` → `byk print paths`，`byk --check` → `byk print check`，`byk __api__ check` → `byk print check --json`，`byk __api__ resolve` → `byk print resolve --json`，`byk __api__ complete` → `byk print candidates`，`byk __api__ completion` → `byk print completion`。不保留兼容层：升级后请重跑一次 `byk file shell add completion`，否则启动文件里的那一行会静默失效。`--json` 现在属于子命令，必须写在它后面；在 `paths <name>`、`completion`、`candidates` 上会报错，不会被忽略。

- **别名寻址**: `byk work@文件.key` / `byk alias@文件.key` → `byk --scope work@文件 key`——点号精确语法移除；`--scope` 只换查找的根，寻址仍用合并空间那套空格写法
- **文件命令**: `byk work@文件 命令` / `byk alias@文件 命令` → `byk file work@文件 命令`——`file` 成为内置命令，不带点的 `work@文件` / `alias@文件` 只剩地址作用，单独执行报 `Unrecognized command or alias`
- **`special@`**: 移除——`byk special@config` / `byk special@shell` 不再存在，`s@config` 也不再解析
- **`file` 的目标**: `byk config` / `byk shell` → `byk file config` / `byk file shell`——`file` 成为内置命令，它后面的词是目标：别名文件地址、`config` 或 `shell`；叫 `config` / `shell` 的别名重新可用，这两个名字不再是命令
- **tap**: 移除——`special@tap`、`clone` / `merge --tap`、`byk.tap.json`、`~/.byk/tap/` 与 tap 的 VS Code schema 全部删去；改用路径、URL 或 `github:` / `gitee:` 简写克隆
- **`$deps` / `add`**: 移除——别名文件不再声明依赖；`$deps`、`.byk_deps/`、`deps` 与 `add` 文件命令、`clone --deps` 及 `${deps_dir}` / `${deps_pip_bin}` / `${deps_npm_bin}` 全部删去；脚本和包改由别名文件之外自行管理
- **`$priority`**: 移除——所有参与合并的文件地位平等；`$priority`、`domains.<名字>.priority` 与 `set --priority` 都不再支持，已有的 `$priority` 会被忽略
- **合并空间**: 文件之间不再互相覆盖——分组取并集，同一叶子被两个文件定义就是冲突，显示为 `multiple sources #clash`；`byk <key>` 拒绝执行并列出文件，`--scope` 仍可指定一份；合并出来的分组以 `#merge-N` 显示计数；`merge.deep` 与 `merge` 设置组一并移除
- **`config`**: `ui` 组移除——`ui.banner` / `ui.domains` 不再存在；裸 `byk` 与 `byk -h` 打印同一页，banner 常开，别名清单不再截断

### 新功能

- **`--scope`**: `byk --scope work@ops deploy prod` 只在一个文件里执行别名，寻址与合并空间同一套空格写法；不给路径列出该文件的别名，单独写 `--scope` 打印它能取的域
- **帮助页**: `Domains:` 段从 `byk -h` 移到 `byk --scope`——域现在只是这个选项的取值，`-h` 的选项表里多了 `--scope`
- **早退选项**: `-h` / `-v` / `--paths` / `--check` 多写词直接报错（`help takes no arguments`），不再静默忽略
- **内置命令**: `file` 在别名查找之前按名字分发，同名别名被遮蔽；`-h` 把它和别名排进同一张按名字排序的 `Command or Aliases:` 表，补全也在第一词给出这个名字
- **`byk -h`**: 与裸 `byk` 同一页——banner、用法、选项、命令与别名清单
- **`config`**: `-h` 提示注册域的写法（`set --new domains.<名字>.path <路径>`）
- **补全**: `--scope` 之后补文件地址，选定文件后只补那个文件里的 key；文件地址不再出现在第一词
- **补全**: `file` 之后补目标（`work@`、`alias@`、`config`、`shell`），再往后补该目标的命令

### 新增功能

- **`print`**：给脚本与插件的只读报告。`paths` 与 `check` 用文本或 `--json` 输出同一份数据；`resolve` 报告别名会执行什么。`print check` 与旧的 `--check` 一样有问题就退出 1，而 `print check --json` 恒退出 0，让编辑器能区分「请求失败」与「byk 发现了问题」——由格式决定什么算失败。`print paths <name>` 打印裸值给 `$(...)` 用。`print` 出现在 `-h` 里、像 `file` 一样参与补全，并有自己的 `-h` 页。不再重复 `file` 与 `expand` 请求：`file <地址> path` 和 `file <地址> json --expand` 已经覆盖。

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