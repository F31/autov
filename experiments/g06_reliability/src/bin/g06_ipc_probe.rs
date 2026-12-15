//! Process-level fixture for the G06 Windows named-pipe IPC slice.
//!
//! The server and client run in separate OS processes. Both enforce a watchdog
//! so a blocked pipe operation cannot leave an orphan process behind if a test
//! fails unexpectedly.

use autov_g06_reliability::{
    current_user_sid, workspace_pipe_name, HandshakeRequest, HandshakeResponse, PipeClient,
    PipeServer, WorkspaceHost, HANDSHAKE_PROTOCOL_VERSION,
};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

const SERVER_WATCHDOG_SECONDS: u64 = 20;
const CLIENT_WATCHDOG_SECONDS: u64 = 15;

fn main() {
    if let Err(message) = run() {
        eprintln!("g06_ipc_probe: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("server") => server(&arguments),
        Some("client") => client(&arguments),
        _ => Err(
            "usage:\n  g06_ipc_probe server <workspace> <workspace_id> <ready_file>\n  g06_ipc_probe client <pipe_name> <workspace_id> <protocol_version> <host_epoch> <connect_timeout_ms> <result_file>"
                .to_string(),
        ),
    }
}

fn server(arguments: &[String]) -> Result<(), String> {
    let workspace = argument(arguments, 1, "workspace")?;
    let workspace_id = argument(arguments, 2, "workspace_id")?;
    let ready_file = argument(arguments, 3, "ready_file")?;
    let workspace_path = Path::new(workspace);

    let pipe_name = workspace_pipe_name(workspace_path).map_err(|error| error.to_string())?;
    let host = WorkspaceHost::open(workspace_path).map_err(|error| error.to_string())?;
    let epoch = host.epoch();
    let user_sid = current_user_sid().map_err(|error| error.to_string())?;
    let server = PipeServer::bind(&pipe_name, &user_sid).map_err(|error| error.to_string())?;
    let (sddl, sddl_error) = match server.security_sddl() {
        Ok(sddl) => (sddl, String::new()),
        Err(error) => (String::new(), error.to_string()),
    };
    let ready = format!(
        "pipe={}\nepoch={}\nuser_sid={}\nsddl={}\nsddl_error={}\n",
        server.pipe_name(),
        epoch,
        user_sid,
        sddl,
        sddl_error
    );
    write_atomic(Path::new(ready_file), &ready)?;
    spawn_watchdog("server", SERVER_WATCHDOG_SECONDS);

    let _response = server
        .serve_one(workspace_id, HANDSHAKE_PROTOCOL_VERSION, epoch)
        .map_err(|error| error.to_string())?;
    drop(host);
    Ok(())
}

fn client(arguments: &[String]) -> Result<(), String> {
    let pipe_name = argument(arguments, 1, "pipe_name")?;
    let workspace_id = argument(arguments, 2, "workspace_id")?;
    let protocol_version = parse_u16(
        argument(arguments, 3, "protocol_version")?,
        "protocol_version",
    )?;
    let host_epoch = parse_u64(argument(arguments, 4, "host_epoch")?, "host_epoch")?;
    let connect_timeout_ms = parse_u64(
        argument(arguments, 5, "connect_timeout_ms")?,
        "connect_timeout_ms",
    )?;
    let result_file = argument(arguments, 6, "result_file")?;
    spawn_watchdog("client", CLIENT_WATCHDOG_SECONDS);

    let request = HandshakeRequest {
        workspace_id: workspace_id.to_string(),
        protocol_version,
        host_epoch,
    };
    let outcome = (|| -> Result<String, autov_g06_reliability::IpcError> {
        let mut client = PipeClient::connect(pipe_name, Duration::from_millis(connect_timeout_ms))?;
        let response = client.handshake(&request)?;
        Ok(response_line(&response))
    })();

    match outcome {
        Ok(line) => {
            write_atomic(Path::new(result_file), &line)?;
            Ok(())
        }
        Err(error) => {
            write_atomic(Path::new(result_file), &format!("error {}", error.code()))?;
            Err(error.to_string())
        }
    }
}

fn response_line(response: &HandshakeResponse) -> String {
    match response {
        HandshakeResponse::Accepted {
            protocol_version,
            host_epoch,
        } => format!("accepted protocol={protocol_version} epoch={host_epoch}"),
        HandshakeResponse::Rejected { code } => format!("rejected {}", code.as_str()),
    }
}

fn argument<'a>(
    arguments: &'a [String],
    index: usize,
    name: &'static str,
) -> Result<&'a str, String> {
    arguments
        .get(index)
        .map(String::as_str)
        .ok_or_else(|| format!("missing argument: {name}"))
}

fn parse_u16(value: &str, name: &'static str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .map_err(|_| format!("invalid {name}: {value}"))
}

fn parse_u64(value: &str, name: &'static str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("invalid {name}: {value}"))
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, content)
        .map_err(|error| format!("write {}: {error}", temporary.display()))?;
    fs::rename(&temporary, path).map_err(|error| format!("rename {}: {error}", path.display()))
}

fn spawn_watchdog(role: &'static str, seconds: u64) {
    let _watchdog = thread::spawn(move || {
        thread::sleep(Duration::from_secs(seconds));
        eprintln!("g06_ipc_probe {role} watchdog expired");
        std::process::exit(1);
    });
}
