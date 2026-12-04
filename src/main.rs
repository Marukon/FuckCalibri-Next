#![windows_subsystem = "windows"]

mod constants;
mod launcher;
mod models;
mod patcher;
mod settings;
mod single_instance;
mod tray;
mod ui;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

use crate::single_instance::SingleInstanceGuard;

fn parse_launch_args<I: IntoIterator<Item = String>>(args: I) -> (bool, bool) {
    let mut silent = false;
    let mut show = false;
    for arg in args {
        if arg.eq_ignore_ascii_case(constants::ARG_SILENT) {
            silent = true;
        } else if arg.eq_ignore_ascii_case(constants::ARG_SHOW) {
            show = true;
        }
    }
    (silent, show)
}

fn main() {
    let (silent, show) = parse_launch_args(std::env::args().skip(1));

    let guard = SingleInstanceGuard::acquire();
    if !guard.is_single_instance() {
        if !silent {
            guard.notify();
        }
        return;
    }

    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    ui::run(silent, show, guard);
    if com_hr.is_ok() {
        unsafe {
            CoUninitialize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_case_insensitively() {
        assert_eq!(parse_launch_args(Vec::<String>::new()), (false, false));
        assert_eq!(parse_launch_args(vec!["/SILENT".into()]), (true, false));
        assert_eq!(parse_launch_args(vec!["/Show".into()]), (false, true));
        assert_eq!(
            parse_launch_args(vec!["/silent".into(), "/show".into()]),
            (true, true)
        );
    }
}
