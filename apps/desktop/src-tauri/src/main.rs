#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod host_proxy;

fn main() {
    let state = match host_proxy::DesktopState::from_environment() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("autov-desktop: {error}");
            std::process::exit(2);
        }
    };
    let result = tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            host_proxy::host_request,
            host_proxy::workbench_context
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("autov-desktop: failed to run workbench: {error}");
        std::process::exit(1);
    }
}
