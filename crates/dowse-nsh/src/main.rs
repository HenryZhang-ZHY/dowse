// Release builds are GUI applications: no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

use std::process::{ExitCode, Termination};

use dowse::app::VERSION;
use dowse::engine::config::ConfigDir;
use dowse::ipc::{self, Launch};
use dowse::launch::{self, Command};
use dowse_nsh::views::{self, App, Start};

/// What the desktop knows the app by, as in packaging/macos/Info.plist. GTK
/// takes no id without a dot in it.
const APP_ID: &str = "io.github.henryzhang-zhy.dowse";

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if dowse::cli::wants_cli(args.get(1)) {
        attach_console();
        std::process::exit(dowse::cli::run(args));
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let command = match dowse::cli::parse_launch(args.into_iter().skip(1), &cwd) {
        Ok(Command::Help) => {
            attach_console();
            print!("{}", launch::USAGE);
            return ExitCode::SUCCESS;
        }
        Ok(command) => command,
        Err(error) => {
            attach_console();
            eprintln!("dowse: {error}");
            return ExitCode::from(2);
        }
    };

    let config_root = dowse::engine::config::default_root();
    if std::env::var_os(launch::TAKE_OVER_ENV).is_some() {
        // SAFETY: no other thread runs yet. The programs this one starts
        // are not taking over.
        unsafe { std::env::remove_var(launch::TAKE_OVER_ENV) };
        ipc::wait_until_gone(&config_root, std::time::Duration::from_secs(30));
    }
    let incoming = match ipc::claim(&config_root, &command) {
        Launch::Forwarded => return ExitCode::SUCCESS,
        Launch::Primary(incoming) => incoming,
    };
    dowse::diagnostics::log::init(&ConfigDir::new(&config_root).logs_dir());
    log::info!(
        "dowse {VERSION} (nsh edition) starting, pid {}, settings in {}",
        std::process::id(),
        config_root.display()
    );

    views::prepare(Start {
        config_root,
        command,
        incoming,
    });
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<App>()),
        platform::AppOptions {
            title: "dowse".to_owned(),
            app_id: APP_ID.to_owned(),
            ..Default::default()
        },
    )
    .report()
}

/// Release builds on Windows have no console of their own; write `--help`,
/// errors and subcommands' output to the console that started them. The
/// terminal does not wait for a GUI program, though; `dowse.com` does this
/// properly.
fn attach_console() {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        unsafe extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        // SAFETY: no pointers; without a parent console output is just lost.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
