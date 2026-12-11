//! Command-line handling.
//!
//! The original accepts `--uninstall-app-id=<id>` (recovered from the binary's
//! string table), which selects a program and starts its uninstaller straight
//! away. The remaining switches mirror the behaviour the original exposes
//! through its menus.

/// What the application should do when it starts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Command {
    /// Show the main window (the default).
    #[default]
    Show,
    /// Uninstall the program with the given id, then exit.
    UninstallApp(String),
    /// List the installed programs on stdout and exit.
    ListPrograms,
    /// Print the version and exit.
    Version,
    /// Print the help text and exit.
    Help,
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    /// The action to take.
    pub command: Command,
    /// Whether the HTML report was requested.
    pub export_html: Option<String>,
    /// Whether the program list should be refreshed on start.
    pub refresh: bool,
}

/// The help text.
pub const HELP: &str = "\
Flux Uninstall — a clean, cross-platform uninstaller

USAGE:
    flux_uninstall [OPTIONS]

OPTIONS:
    --uninstall-app-id=<ID>   Uninstall the program with the given id and exit
    --list                    List the installed programs and exit
    --export-html=<PATH>      Write the HTML report to PATH and exit
    --refresh                 Refresh the program list on start
    -h, --help                Show this help
    -V, --version             Show the version

The original application exposes the same behaviour through its menus:
uninstall, force removal, batch removal, HTML export and the start-up
program manager.
";

/// Parse the command line arguments.
pub fn parse<I, S>(args: I) -> Options
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut options = Options::default();
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        let arg = arg.as_ref();
        let lower = arg.to_ascii_lowercase();

        if lower == "--uninstall-app-id" {
            // The value may come as the next argument.
            if let Some(value) = args.next() {
                options.command = Command::UninstallApp(value.as_ref().to_string());
            }
            continue;
        }
        if let Some(value) = arg
            .get("--uninstall-app-id=".len()..)
            .filter(|_| lower.starts_with("--uninstall-app-id="))
        {
            // The value keeps its original case: registry ids are case
            // sensitive when they are matched against the program list.
            options.command = Command::UninstallApp(value.to_string());
            continue;
        }
        if lower == "--list" || lower == "-l" {
            options.command = Command::ListPrograms;
            continue;
        }
        if let Some(value) = arg
            .get("--export-html=".len()..)
            .filter(|_| lower.starts_with("--export-html="))
        {
            options.export_html = Some(value.to_string());
            continue;
        }
        if lower == "--export-html" {
            options.export_html = args.next().map(|v| v.as_ref().to_string());
            continue;
        }
        if lower == "--refresh" {
            options.refresh = true;
            continue;
        }
        if lower == "-h" || lower == "--help" || lower == "/?" {
            options.command = Command::Help;
            continue;
        }
        if lower == "-v" || lower == "--version" {
            options.command = Command::Version;
            continue;
        }
    }

    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_original_switch() {
        let o = parse(["--uninstall-app-id=HKLM\\Software\\Foo"]);
        assert_eq!(
            o.command,
            Command::UninstallApp("HKLM\\Software\\Foo".to_string())
        );
    }

    #[test]
    fn parses_a_separate_value() {
        let o = parse(["--uninstall-app-id", "abc"]);
        assert_eq!(o.command, Command::UninstallApp("abc".to_string()));
    }

    #[test]
    fn defaults_to_show() {
        assert_eq!(parse(Vec::<String>::new()).command, Command::Show);
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse(["--help"]).command, Command::Help);
        assert_eq!(parse(["-V"]).command, Command::Version);
        assert_eq!(parse(["--list"]).command, Command::ListPrograms);
    }

    #[test]
    fn parses_export_html() {
        let o = parse(["--export-html=/tmp/report.html"]);
        assert_eq!(o.export_html.as_deref(), Some("/tmp/report.html"));
    }
}
