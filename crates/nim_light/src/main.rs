use std::{fs, path::PathBuf, process::ExitCode};

use nim_light::{board::Maze, ui::Config};

const USAGE: &str = "\
usage: nim_light [--cache PATH] [--maze PATH]

  --cache PATH   solver cache file for S/L in the editor (default nim_light.cache)
  --maze PATH    board file for W/R in the editor (default nim_light.maze);
                 an existing file given here is also the starting board";

fn main() -> ExitCode {
    let config = match parse(std::env::args().skip(1)) {
        Ok(Some(config)) => config,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    match nim_light::ui::run(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("nim_light: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The configuration, or `None` when only help was asked for.
fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Config>, String> {
    let mut config = Config::default();
    let mut maze_given = false;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a path\n{USAGE}"));
        match arg.as_str() {
            "--cache" => config.cache_path = PathBuf::from(value()?),
            "--maze" => {
                config.maze_path = PathBuf::from(value()?);
                maze_given = true;
            }
            "-h" | "--help" => return Ok(None),
            _ => return Err(format!("unknown argument {arg:?}\n{USAGE}")),
        }
    }
    if maze_given && config.maze_path.exists() {
        let path = &config.maze_path;
        let maze = fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| text.parse::<Maze>().map_err(|error| error.to_string()))
            .map_err(|error| format!("cannot read the board {}: {error}", path.display()))?;
        config.maze = Some(maze);
    }
    Ok(Some(config))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(args: &[&str]) -> Result<Option<Config>, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn arguments_set_paths_and_load_existing_boards() {
        let config = args(&[]).unwrap().unwrap();
        assert_eq!(config.cache_path, PathBuf::from("nim_light.cache"));
        assert!(config.maze.is_none());
        assert!(args(&["--help"]).unwrap().is_none());
        assert!(args(&["--cache"]).is_err());
        assert!(args(&["--bogus"]).is_err());

        let dir = std::env::temp_dir().join(format!("nim_light-cli-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let board = dir.join("board.maze");
        let missing = dir.join("missing.maze");
        let missing = missing.to_str().unwrap();
        let config = args(&["--maze", missing, "--cache", "x.cache"])
            .unwrap()
            .unwrap();
        assert_eq!(config.cache_path, PathBuf::from("x.cache"));
        assert!(config.maze.is_none());

        fs::write(&board, Maze::open(2, 2).to_string()).unwrap();
        let config = args(&["--maze", board.to_str().unwrap()]).unwrap().unwrap();
        assert_eq!(config.maze, Some(Maze::open(2, 2)));
        fs::write(&board, "garbage").unwrap();
        assert!(args(&["--maze", board.to_str().unwrap()]).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
