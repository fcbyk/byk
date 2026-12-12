/**
 * 首页（theme/components/Home.tsx）的翻译文本。
 *
 * 单独抽成模块是为了双向复用：
 * - rspress.config.ts 把它作为 i18nSource 传给 rspress
 * - Home.tsx 通过 useI18n<typeof i18nSource>() 获得 key 的类型提示
 *
 * 新增文案时在此处添加，key 会自动进入两边的类型。
 */
export const i18nSource = {
  homeLede: {
    zh: '一个专注于执行别名的 CLI',
    en: 'A CLI that only runs aliases',
  },
  homeSub: {
    zh: '命令写进',
    en: 'Write commands into',
  },
  homeSubTail: {
    zh: '，短名字调用',
    en: ', and call them by short names',
  },
  homeCopyAria: {
    zh: '复制安装命令',
    en: 'Copy install command',
  },
  homeViewDocs: {
    zh: '查看文档',
    en: 'View Docs',
  },
  homeFeatLabel: {
    zh: '核心',
    en: 'Core',
  },
  homeFeatTitle: {
    zh: '写 JSON，敲短命令',
    en: 'Write JSON, run short commands',
  },
  homeFeatSub: {
    zh: '一个文件说清项目里所有命令，调用时不用记完整路径和参数',
    en: 'One file holds every command in your project — no full paths or arguments to memorize',
  },
  homeFeat1Title: {
    zh: '命令别名',
    en: 'Command Aliases',
  },
  homeFeat1DescA: {
    zh: '占位符、',
    en: 'placeholders,',
  },
  homeFeat1Sep: {
    zh: '、',
    en: ' / ',
  },
  homeFeat1DescB: {
    zh: '三级继承，',
    en: 'three-level inheritance for',
  },
  homeFeat1DescC: {
    zh: '变量与平台映射。',
    en: 'variables with platform mapping.',
  },
  homeFeat1More: {
    zh: '别名配置',
    en: 'Alias Configuration',
  },
  homeFeat2Title: {
    zh: '依赖跟着别名走',
    en: 'Dependencies travel with the alias',
  },
  homeFeat2DescA: {
    zh: '$deps 里写文件、pip 包与 npm 包，装进这个文件自己的目录；装现成的就',
    en: 'Files, pip packages, and npm packages go into $deps and install into that file\'s own directory; for a published one, ',
  },
  homeFeat2Token: {
    zh: 'byk -c add user/repo/key',
    en: 'byk -c add user/repo/key',
  },
  homeFeat2DescB: {
    zh: '，依赖与安装记录一次做完。',
    en: ' brings its dependencies and install record in one step.',
  },
  homeFeat2More: {
    zh: '安装与依赖',
    en: 'Install & Dependencies',
  },
  homeShowLabel: {
    zh: '命令别名',
    en: 'Command Aliases',
  },
  homeShowTitle: {
    zh: '家目录那份，不用开编辑器',
    en: 'The home copy, without an editor',
  },
  homeShowSub: {
    zh: '项目里的别名文件手写最直接；家目录那份 ~/.byk/alias/ 用文件命令改，不必开编辑器。',
    en: 'In a project the file is easiest to write by hand; for ~/.byk/alias/, file commands do it without an editor.',
  },
  homeShowCommands: {
    zh: '改文件不用手写 JSON',
    en: 'edit without hand-written JSON',
  },
  homeWhyLabel: {
    zh: '为什么选 byk',
    en: 'Why byk',
  },
  homeWhyTitle: {
    zh: '少记一点，少猜一点',
    en: 'Less to memorize, less to guess',
  },
  homeWhy1Term: {
    zh: '目录即空间',
    en: 'The directory is the namespace',
  },
  homeWhy1BodyA: {
    zh: '当前目录与',
    en: 'The current directory and',
  },
  homeWhy1BodyB: {
    zh: '地位平等：进项目就能敲项目里的短名字，离开后家目录那份照常可用。',
    en: 'have equal standing: project aliases work as soon as you cd in, and the home copy works anywhere.',
  },
  homeWhy2Term: {
    zh: '冲突不猜',
    en: 'No guessing conflicts',
  },
  homeWhy2BodyA: {
    zh: '同一个叶子被两个文件定义时不会替你挑一个——列出全部来源并拒绝执行，要指定就加',
    en: 'A leaf defined by two files is never picked for you — every source is listed and the call is refused; to choose one, add',
  },
  homeWhy2BodyB: {
    zh: '。',
    en: '.',
  },
  homeWhy3Term: {
    zh: '一个二进制',
    en: 'One binary',
  },
  homeWhy3Body: {
    zh: 'Rust 编译的单个文件，macOS / Linux / Windows（x86_64 / arm64）原生运行，安装只是把它放进 PATH。',
    en: 'A single Rust-compiled file that runs natively on macOS / Linux / Windows (x86_64 / arm64); installing just puts it on PATH.',
  },
  homeWhy4Term: {
    zh: '编辑器与补全',
    en: 'Editors and completion',
  },
  homeWhy4BodyA: {
    zh: '装好 VS Code 插件，在',
    en: 'With the VS Code extension, right-click inside',
  },
  homeWhy4BodyB: {
    zh: '里右键就能跑光标处的别名，也能从命令面板检索全部；zsh、bash、fish 与 PowerShell 的补全读同一个只读接口。',
    en: 'to run the alias under your cursor, and search every alias from the command palette; zsh, bash, fish, and PowerShell completion all read the same read-only interface.',
  },
  homeCloseSub: {
    zh: '几秒钟安装，把常用命令收成短名字',
    en: 'Install in seconds and turn everyday commands into short names',
  },
  homeCloseCta: {
    zh: '查看 CLI 文档',
    en: 'View CLI Docs',
  },
} satisfies Record<string, Record<string, string>>;