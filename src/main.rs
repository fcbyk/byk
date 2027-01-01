mod alias;
mod app;
mod builtin;
mod cli;
mod completion;
mod execution;
mod file;
mod i18n;
mod integrity;
mod model;
mod net;
mod outcome;
mod output;
mod resolve;
mod utils;

use std::process::exit;

use cli::Cli;
use model::PathLayout;

/// 管道下游提前关闭时（如 `byk -h | head`），按 Unix 惯例静默退出，
/// 而不是让 `println!` 抛出 `Broken pipe` 再 panic。
#[cfg(unix)]
fn restore_sigpipe() {
    // SAFETY: 只把 SIGPIPE 的处置恢复为默认值，不接触内存或指针。
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

#[cfg(not(unix))]
fn restore_sigpipe() {}

fn main() {
    restore_sigpipe();

    let layout = match PathLayout::new() {
        Ok(layout) => layout,
        Err(message) => {
            eprintln!("{message}");
            exit(1);
        }
    };

    let cli = Cli::parse();
    let code = app::run(&cli, &layout);
    if code != 0 {
        exit(code);
    }
}
