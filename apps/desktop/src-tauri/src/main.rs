#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod host_proxy;
mod media_protocol;

fn main() {
    let state = match host_proxy::DesktopState::from_environment() {
        Ok(state) => state,
        Err(error) => {
            eprintln!("autov-desktop: {error}");
            std::process::exit(2);
        }
    };
    let media_workspace = state.workspace().clone();
    let result = tauri::Builder::default()
        .register_uri_scheme_protocol("autov-media", move |_context, request| {
            let method = request.method().as_str();
            let uri_path = request.uri().path();
            let range = request
                .headers()
                .get("range")
                .and_then(|value| value.to_str().ok());
            let reply = media_protocol::handle_media_request(
                &media_workspace,
                method,
                uri_path,
                range,
            );
            let status = tauri::http::StatusCode::from_u16(reply.status)
                .unwrap_or(tauri::http::StatusCode::INTERNAL_SERVER_ERROR);
            let mut response = tauri::http::Response::new(reply.body);
            *response.status_mut() = status;
            let headers = response.headers_mut();
            for (name, value) in reply.headers {
                if let (Ok(name), Ok(value)) = (
                    tauri::http::HeaderName::from_bytes(name.as_bytes()),
                    tauri::http::HeaderValue::from_str(&value),
                ) {
                    headers.insert(name, value);
                }
            }
            response
        })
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
