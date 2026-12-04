mod alias;
mod alias_list;
mod api;
mod app;
mod banner;
mod builtin;
mod completion;
mod dashboard;
mod deps;
mod execution;
mod filecmd;
mod help;
mod model;
mod net;
mod options;
mod resolve;
mod utils;

use std::process::exit;

use model::PathLayout;

/// 管道下游提前关闭时（如 `byk | head`），按 Unix 惯例静默退出，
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

    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = app::run(&args, &layout);
    if code != 0 {
        exit(code);
    }
}
