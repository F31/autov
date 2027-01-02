use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::{exit, Command};
use std::time::{SystemTime, UNIX_EPOCH};

fn log(line: &str) {
    if let Ok(path) = env::var("T05_WORKER_WRAPPER_LOG") {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{} {}", now_ms(), line);
        }
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0)
}

fn main() {
    let block = env::var("T05_WORKER_BLOCK_FILE").unwrap_or_default();
    let args: Vec<String> = env::args().skip(1).collect();
    if !block.is_empty() && Path::new(&block).exists() {
        log(&format!(
            "invocation=blocked pid={} args={:?}",
            std::process::id(),
            args
        ));
        eprintln!("t05 controlled worker failure: block file exists");
        exit(17);
    }
    let real_worker = match env::var("T05_REAL_WORKER") {
        Ok(value) if !value.trim().is_empty() => value,
        _ => {
            log("invocation=error missing T05_REAL_WORKER");
            eprintln!("t05 worker wrapper: missing T05_REAL_WORKER");
            exit(19);
        }
    };
    log(&format!(
        "invocation=delegate pid={} real_worker={} args={:?}",
        std::process::id(),
        real_worker,
        args
    ));
    let status = Command::new(&real_worker).args(env::args_os().skip(1)).status();
    match status {
        Ok(status) => {
            let code = status.code().unwrap_or(1);
            log(&format!(
                "invocation=delegated_exit pid={} child_exit={}",
                std::process::id(),
                status_code_text(code)
            ));
            exit(code);
        }
        Err(error) => {
            log(&format!(
                "invocation=error pid={} error={}",
                std::process::id(),
                error
            ));
            eprintln!("t05 worker wrapper could not start real worker: {error}");
            exit(19);
        }
    }
}

fn status_code_text(code: i32) -> String {
    code.to_string()
}
