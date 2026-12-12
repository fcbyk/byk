import { useState } from 'react';
import { Link } from '@rspress/core/theme';
import { useI18n, useLang, useSite } from '@rspress/core/runtime';
import type { i18nSource } from '../../i18n';
import { BYK_VERSION } from '../generated/version';
import './home.css';

/**
 * byk docs — 自定义首页
 *
 * 设计方向：terminal-native。
 * byk 是终端工具，只有一个概念：别名。
 * 所以页面克制——等宽字体扛个性，颜色只活在终端里，
 * 其余是 ink-on-paper + 发丝线。
 *
 * signature：Hero 的终端块，带真实 ANSI 风格语法着色与闪烁光标。
 *
 * i18n：所有文案通过 useI18n() 从 rspress.config.ts 的 i18nSource 读取，
 * 含行内代码片的句子拆成 A/B 两个 key，中间保留 <span className="b-ic">。
 */
type InstallTab = 'pip' | 'curl' | 'ps';

const INSTALLS: Record<InstallTab, { label: string; cmd: string }> = {
  pip: {
    label: 'pip',
    cmd: 'pip install byk',
  },
  curl: {
    label: 'macOS & Linux',
    cmd: 'curl -fsSL https://cli.fcbyk.com/install.sh | bash',
  },
  ps: {
    label: 'Windows',
    cmd: 'powershell -c "irm https://cli.fcbyk.com/install.ps1 | iex"',
  },
};

export function BykHome() {
  // 泛型参数让 t() 接受 i18n.ts 里定义的 key，拼错会有类型报错
  const t = useI18n<typeof i18nSource>();
  const lang = useLang();
  const { site } = useSite();
  // rspress 的 Link 不会自动加语言前缀（只有导航/侧边栏/正文链接会）：
  // 默认语言路由无前缀，其他语言需手动加 /{lang}
  const langPrefix = lang === site.lang ? '' : `/${lang}`;
  const [activeTab, setActiveTab] = useState<InstallTab>('pip');
  const [copied, setCopied] = useState(false);

  const copyInstall = () => {
    navigator.clipboard?.writeText(INSTALLS[activeTab].cmd).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    });
  };

  return (
    <main className="byk-home">
      {/* ============ Hero ============ */}
      <header className="b-shell b-hero b-reveal">
        <div className="b-hero__eyebrow">
          <span className="b-dot" />
          <span>v{BYK_VERSION}</span>
          <span style={{ opacity: 0.4 }}>·</span>
          <span>MIT</span>
          <span style={{ opacity: 0.4 }}>·</span>
          <span>Rust</span>
        </div>

        <h1 className="b-hero__wordmark">
          byk<span className="b-caret" aria-hidden="true" />
        </h1>

        <p className="b-hero__lede">{t('homeLede')}</p>
        <p className="b-hero__sub">
          {t('homeSub')} <span className="b-ic">*.byk.json</span>
          {t('homeSubTail')}
        </p>

        <div className="b-install-row">
          <div className="b-install-tabs">
            {(Object.keys(INSTALLS) as InstallTab[]).map((k) => (
              <button
                key={k}
                type="button"
                className={
                  'b-install-tab' +
                  (k === activeTab ? ' b-install-tab--active' : '')
                }
                onClick={() => { setActiveTab(k); setCopied(false); }}
                aria-pressed={k === activeTab}
              >
                {INSTALLS[k].label}
              </button>
            ))}
          </div>
          <div className="b-copy">
            <span className="b-copy__cmd">
              <span className="b-prompt">$</span>
              {INSTALLS[activeTab].cmd}
            </span>
            <button
              type="button"
              className={
                'b-copy__btn' + (copied ? ' b-copy__btn--done' : '')
              }
              onClick={copyInstall}
              aria-label={t('homeCopyAria')}
            >
              {copied ? 'copied ✓' : 'copy'}
            </button>
          </div>
          <div className="b-links">
            <Link href={`${langPrefix}/cli/index`} className="b-link">
              {t('homeViewDocs')}
              <Arrow />
            </Link>
            <a
              href="https://github.com/fcbyk/byk"
              target="_blank"
              rel="noreferrer"
              className="b-link b-link--dim"
            >
              GitHub
            </a>
          </div>
        </div>

        {/* Hero terminal — the signature */}
        <div className="b-hero__term">
          <div className="b-term">
            <div className="b-term__bar">
              <span className="b-term__dot b-term__dot--r" />
              <span className="b-term__dot b-term__dot--y" />
              <span className="b-term__dot b-term__dot--g" />
              <span className="b-term__title">~ — byk</span>
            </div>
            <pre className="b-term__body">
              <code>
                <span className="t-p">$ </span>
                <span className="t-c">byk -c file alias@hi init</span>
                {'\n'}
                <span className="t-x">Created ~/.byk/alias/hi.byk.json</span>
                {'\n\n'}
                <span className="t-p">$ </span>
                <span className="t-c">byk -c file alias@hi set hello</span>{' '}
                <span className="t-a">--cmd</span>{' '}
                <span className="t-v">{'"echo hello world"'}</span>
                {'\n'}
                <span className="t-x">Set hello in ~/.byk/alias/hi.byk.json</span>
                {'\n\n'}
                <span className="t-p">$ </span>
                <span className="t-c">byk hello</span>
                {'\n'}
                <span className="t-o">hello world</span>
              </code>
            </pre>
          </div>
        </div>
      </header>

      {/* ============ Features ============ */}
      <section className="b-shell b-section b-reveal">
        <div className="b-head">
          <span className="b-head__label">{t('homeFeatLabel')}</span>
          <h2 className="b-head__title">{t('homeFeatTitle')}</h2>
          <p className="b-head__sub">{t('homeFeatSub')}</p>
        </div>

        <div className="b-features">
          <Link href={`${langPrefix}/cli/alias/config`} className="b-feature">
            <span className="b-feature__mark">run.byk.json</span>
            <h3 className="b-feature__title">{t('homeFeat1Title')}</h3>
            <p className="b-feature__desc">
              <span className="b-ic">{'{xxx}'}</span>{' '}
              {t('homeFeat1DescA')}
              <span className="b-ic">$cwd</span>
              {t('homeFeat1Sep')}
              <span className="b-ic">$mode</span>{' '}
              {t('homeFeat1DescB')}
              <span className="b-ic">$var</span>{' '}
              {t('homeFeat1DescC')}
            </p>
            <span className="b-feature__more">
              {t('homeFeat1More')} <Arrow />
            </span>
          </Link>

          <Link href={`${langPrefix}/cli/file`} className="b-feature">
            <span className="b-feature__mark">byk -c file work@run set</span>
            <h3 className="b-feature__title">{t('homeFeat2Title')}</h3>
            <p className="b-feature__desc">
              {t('homeFeat2DescA')}{' '}
              <span className="b-ic">{t('homeFeat2Token')}</span>{' '}
              {t('homeFeat2DescB')}{' '}
              <span className="b-ic">{t('homeFeat2Token2')}</span>{' '}
              {t('homeFeat2DescC')}
            </p>
            <span className="b-feature__more">
              {t('homeFeat2More')} <Arrow />
            </span>
          </Link>
        </div>
      </section>

      {/* ============ Alias showcase ============ */}
      <section className="b-shell b-section b-reveal">
        <div className="b-head">
          <span className="b-head__label">{t('homeShowLabel')}</span>
          <h2 className="b-head__title">{t('homeShowTitle')}</h2>
          <p className="b-head__sub">{t('homeShowSub')}</p>
        </div>

        <div className="b-duo">
          <div className="b-duo__col">
            <p className="b-duo__caption">
              <span className="b-tag">terminal</span> · {t('homeShowCommands')}
            </p>
            <div className="b-term">
              <div className="b-term__bar">
                <span className="b-term__dot b-term__dot--r" />
                <span className="b-term__dot b-term__dot--y" />
                <span className="b-term__dot b-term__dot--g" />
                <span className="b-term__title">terminal</span>
              </div>
              <pre className="b-term__body b-term__body--sm">
                <code>
                  <span className="t-p">$ </span>
                  <span className="t-c">byk -c file alias@ops init</span>
                  {'\n\n'}
                  <span className="t-p">$ </span>
                  <span className="t-c">byk -c file alias@ops set clean</span> <span className="t-a">--cmd</span>{' '}
                  <span className="t-v">{'"go clean -cache"'}</span>
                  {'\n\n'}
                  <span className="t-p">$ </span>
                  <span className="t-c">byk -c file alias@ops set serve</span> <span className="t-a">--cmd</span>{' '}
                  <span className="t-v">{'"go run ./cmd/api"'}</span>
                  {'\n\n'}
                  <span className="t-p">$ </span>
                  <span className="t-c">byk -c file alias@ops set deploy</span> <span className="t-a">--cmd</span>{' '}
                  <span className="t-v">{'"deploy --env {env}"'}</span> {'\\'}
                  {'\n'}
                  <span className="t-a">{'    --mode interactive'}</span>
                </code>
              </pre>
            </div>
          </div>

          <div className="b-duo__col">
            <p className="b-duo__caption">
              <span className="b-tag">config</span> · ~/.byk/alias/ops.byk.json
            </p>
            <div className="b-term">
              <div className="b-term__bar">
                <span className="b-term__dot b-term__dot--r" />
                <span className="b-term__dot b-term__dot--y" />
                <span className="b-term__dot b-term__dot--g" />
                <span className="b-term__title">ops.byk.json</span>
              </div>
              <pre className="b-term__body b-term__body--sm">
                <code>{'{'}<br />
{`  `}<span className="t-k">{`"clean"`}</span>{`: `}<span className="t-v">{`"go clean -cache"`}</span>{`,`}<br />
{`  `}<span className="t-k">{`"deploy"`}</span>{`: {`}<br />
{`    `}<span className="t-k">{`"$cmd"`}</span>{`: `}<span className="t-v">{`"deploy --env {env}"`}</span>{`,`}<br />
{`    `}<span className="t-k">{`"$mode"`}</span>{`: `}<span className="t-v">{`"interactive"`}</span><br />
{`  }`}<br />
{`  `}<span className="t-k">{`"serve"`}</span>{`: `}<span className="t-v">{`"go run ./cmd/api"`}</span><br />
{`}`}
                </code>
              </pre>
            </div>
          </div>
        </div>
      </section>

      {/* ============ CLI surface ============ */}
      <section className="b-shell b-section b-reveal">
        <div className="b-head">
          <span className="b-head__label">{t('homeCliLabel')}</span>
          <h2 className="b-head__title">{t('homeCliTitle')}</h2>
          <p className="b-head__sub">{t('homeCliSub')}</p>
        </div>

        <div className="b-tiles">
          <div className="b-tile">
            <span className="b-tile__label">{t('homeTile1Label')}</span>
            <p className="b-tile__cmd">byk -h</p>
            <p className="b-tile__desc">{t('homeTile1Desc')}</p>
          </div>
          <div className="b-tile">
            <span className="b-tile__label">{t('homeTile2Label')}</span>
            <p className="b-tile__cmd">byk -V</p>
            <p className="b-tile__desc">{t('homeTile2Desc')}</p>
          </div>
          <div className="b-tile">
            <span className="b-tile__label">{t('homeTile3Label')}</span>
            <p className="b-tile__cmd">byk -c print paths</p>
            <p className="b-tile__desc">{t('homeTile3Desc')}</p>
          </div>
          <div className="b-tile">
            <span className="b-tile__label">{t('homeTile5Label')}</span>
            <p className="b-tile__cmd">byk -c print check</p>
            <p className="b-tile__desc">{t('homeTile5Desc')}</p>
          </div>
          <div className="b-tile">
            <span className="b-tile__label">{t('homeTile6Label')}</span>
            <p className="b-tile__cmd">byk -c file alias@ops -h</p>
            <p className="b-tile__desc">{t('homeTile6Desc')}</p>
          </div>
          <div className="b-tile">
            <span className="b-tile__label">{t('homeTile4Label')}</span>
            <p className="b-tile__cmd">byk -c print -h</p>
            <p className="b-tile__desc">{t('homeTile4Desc')}</p>
          </div>
        </div>
      </section>

      {/* ============ Why byk ============ */}
      <section className="b-shell b-section b-reveal">
        <div className="b-head">
          <span className="b-head__label">{t('homeWhyLabel')}</span>
          <h2 className="b-head__title">{t('homeWhyTitle')}</h2>
        </div>

        <div className="b-why">
          <div className="b-why__item">
            <div className="b-why__term">
              <span className="b-idx">01</span>
              <strong>{t('homeWhy1Term')}</strong>
            </div>
            <p>
              {t('homeWhy1BodyA')}{' '}
              <span className="b-ic">byk &lt;alias&gt;</span>{' '}
              {t('homeWhy1BodyB')}
            </p>
          </div>
          <div className="b-why__item">
            <div className="b-why__term">
              <span className="b-idx">02</span>
              <strong>{t('homeWhy2Term')}</strong>
            </div>
            <p>
              {t('homeWhy2BodyA')}{' '}
              <span className="b-ic">--scope</span>
              {t('homeWhy2BodyB')}
            </p>
          </div>
          <div className="b-why__item">
            <div className="b-why__term">
              <span className="b-idx">03</span>
              <strong>{t('homeWhy3Term')}</strong>
            </div>
            <p>{t('homeWhy3Body')}</p>
          </div>
          <div className="b-why__item">
            <div className="b-why__term">
              <span className="b-idx">04</span>
              <strong>{t('homeWhy4Term')}</strong>
            </div>
            <p>
              {t('homeWhy4BodyA')}{' '}
              <span className="b-ic">*.byk.json</span>{' '}
              {t('homeWhy4BodyB')}
            </p>
          </div>
        </div>
      </section>

      {/* ============ Closing ============ */}
      <section className="b-shell b-close b-reveal">
        <div className="b-close__wordmark">
          byk<span className="b-caret" aria-hidden="true" />
        </div>
        <p className="b-close__sub">{t('homeCloseSub')}</p>
        <div className="b-close__actions">
          <Link href={`${langPrefix}/cli/index`} className="b-btn b-btn--solid">
            {t('homeCloseCta')}
            <Arrow />
          </Link>
          <a
            href="https://github.com/fcbyk/byk"
            target="_blank"
            rel="noreferrer"
            className="b-btn b-btn--outline"
          >
            <GitHubIcon />
            Star on GitHub
          </a>
        </div>
      </section>
    </main>
  );
}

function Arrow() {
  return (
    <svg
      viewBox="0 0 24 24"
      width="15"
      height="15"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M5 12h14M13 6l6 6-6 6" />
    </svg>
  );
}

function GitHubIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      width="16"
      height="16"
      fill="currentColor"
      aria-hidden="true"
    >
      <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.1.79-.25.79-.56v-2c-3.2.69-3.87-1.37-3.87-1.37-.52-1.33-1.27-1.68-1.27-1.68-1.04-.71.08-.7.08-.7 1.15.08 1.76 1.18 1.76 1.18 1.02 1.76 2.69 1.25 3.35.96.1-.74.4-1.25.72-1.54-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.29 1.18-3.1-.12-.29-.51-1.47.11-3.06 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.78 0c2.2-1.49 3.17-1.18 3.17-1.18.62 1.59.23 2.77.11 3.06.73.81 1.18 1.84 1.18 3.1 0 4.42-2.69 5.39-5.26 5.68.41.36.78 1.07.78 2.16v3.2c0 .31.21.67.8.56C20.21 21.39 23.5 17.08 23.5 12 23.5 5.65 18.35.5 12 .5Z" />
    </svg>
  );
}

export default BykHome;
