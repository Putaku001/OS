#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Result, bail};
use percival_core::{Client, run_daemon, run_hook};

const HELP: &str = "percival-core [run|daemon|hook|toggle|status|stellar|percival|stop]
  run      Inicia el demonio y el atajo Win + Ctrl (predeterminado).
  daemon   Inicia solo el demonio IPC.
  hook     Conecta el atajo al demonio de esta sesión.
  toggle   Activa o pausa la telemetría.
  status   Imprime el último estado en JSON.
  stellar  Inicia el segundo entorno o lo reinicia tras un fallo.
  percival Vuelve al escritorio y apaga el segundo entorno.
  stop     Detiene el demonio y su atajo.";

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "run".into());
    if args.next().is_some() {
        bail!("{HELP}");
    }
    match command.as_str() {
        "run" => run_daemon(true),
        "host" => percival_core::run_for_host(std::env::var("PERCIVAL_HOST_PID")?.parse()?),
        "stellar" => Client::connect()?.set_stellar(true),
        "percival" => Client::connect()?.set_stellar(false),
        "daemon" => run_daemon(false),
        "hook" => run_hook(),
        "toggle" => Client::connect()?.toggle(),
        "stop" => Client::connect()?.stop(),
        "status" => {
            let state = Client::connect()?.status()?;
            println!("{}", serde_json::to_string(&state)?);
            Ok(())
        }
        "help" | "-h" | "--help" => {
            println!("{HELP}");
            Ok(())
        }
        _ => bail!("{HELP}"),
    }
}
