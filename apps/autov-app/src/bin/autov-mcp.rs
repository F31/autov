use autov_app::host_connect::connect_or_start;
use autov_app::mcp_server::{handle_mcp_line, McpHostHandler};
use autov_contracts::api::{HostRequest, HostResponse};
use autov_contracts::error::{CoreError, ErrorCode};
use autov_kernel::HostClient;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;

struct ClientHost {
    client: Mutex<HostClient>,
}

impl McpHostHandler for ClientHost {
    fn handle_host_request(&self, request: HostRequest) -> HostResponse {
        let response = match self.client.lock() {
            Ok(mut client) => client.request(&request),
            Err(_) => {
                return HostResponse::Error(CoreError::new(
                    ErrorCode::Internal,
                    "MCP host client lock is poisoned",
                ))
            }
        };
        match response {
            Ok(response) => response,
            Err(error) => HostResponse::Error(CoreError::new(
                ErrorCode::HostUnavailable,
                format!("MCP host transport failed: {error}"),
            )),
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("autov-mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

enum ParsedArguments {
    Help,
    Workspace(Option<PathBuf>),
}

fn parse_arguments() -> Result<ParsedArguments, Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let mut workspace = None;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--workspace" => {
                let value = arguments
                    .next()
                    .ok_or("--workspace requires a path")?;
                workspace = Some(PathBuf::from(value));
            }
            "--help" | "-h" => {
                println!("autov-mcp [--workspace <path>]");
                println!("MCP stdio adapter for the single local autov Core Host.");
                return Ok(ParsedArguments::Help);
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }
    Ok(ParsedArguments::Workspace(workspace))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = match parse_arguments()? {
        ParsedArguments::Help => return Ok(()),
        ParsedArguments::Workspace(workspace) => workspace
            .or_else(|| std::env::var_os("AUTOV_WORKSPACE").map(PathBuf::from))
            .unwrap_or(std::env::current_dir()?),
    };
    let client = connect_or_start(&workspace)?;
    let host = ClientHost {
        client: Mutex::new(client),
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = handle_mcp_line(&host, &line) {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
    Ok(())
}
