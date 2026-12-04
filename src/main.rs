mod alias;
mod alias_list;
mod api;
mod app;
mod builtin;
mod cli;
mod completion;
mod dashboard;
mod deps;
mod execution;
mod filecmd;
mod model;
mod net;
mod options;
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

    let layout = PathLayout::new();

    let cli = Cli::parse();
    let code = app::run(&cli, &layout);
    if code != 0 {
        exit(code);
    }
}
