//! The help pages, laid out by hand: clap neither groups flags nor aligns
//! what they take. A test holds them to the flags there are.

pub const OUI: &str = include_str!("help/oui.txt");
pub const OUI_LONG: &str = include_str!("help/oui-long.txt");
pub const STAT: &str = include_str!("help/stat.txt");
pub const RESULTS: &str = include_str!("help/results.txt");
pub const READ: &str = include_str!("help/read.txt");
pub const EXTERNAL: &str = include_str!("help/external.txt");

/// A clap template of the page alone, set as `about`.
pub const PAGE: &str = "{about}";

#[cfg(test)]
mod tests {
    use clap::{Command, CommandFactory};

    use crate::Cli;

    /// Each command with its `-h` and `--help` pages.
    fn pages() -> Vec<(Command, String, String)> {
        let mut oui = Cli::command();
        oui.build();
        let commands = oui.get_subcommands().cloned().collect::<Vec<_>>();
        let commands = std::iter::once(oui).chain(commands);
        let page = |mut c: Command| {
            let short = c.render_help().to_string();
            let long = c.render_long_help().to_string();
            (c, short, long)
        };
        commands.filter(|c| c.get_name() != "help").map(page).collect()
    }

    /// Whether a line of `page` starts with `entry`, as a flag's or a
    /// command's does.
    fn lists(page: &str, entry: &str) -> bool {
        page.lines().any(|line| {
            let rest = line.trim_start().strip_prefix(entry);
            rest.is_some_and(|r| r.is_empty() || r.starts_with(' '))
        })
    }

    #[test]
    fn every_flag_and_command_is_on_its_pages() {
        for (command, short, long) in pages() {
            for page in [&short, &long] {
                let at = format!("oui {}:\n{page}", command.get_name());
                for arg in command.get_arguments() {
                    let Some(name) = arg.get_long() else { continue };
                    if name == "help" {
                        continue;
                    }
                    let entry = match arg.get_short() {
                        Some(short) => format!("-{short}, --{name}"),
                        None => format!("--{name}"),
                    };
                    assert!(lists(page, &entry), "no {entry} in {at}");
                }
                for sub in command.get_subcommands() {
                    let name = sub.get_name();
                    if name != "help" {
                        assert!(lists(page, name), "no {name} in {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_value_a_flag_takes_is_on_its_pages() {
        for (command, short, long) in pages() {
            for arg in command.get_arguments() {
                if !arg.get_action().takes_values() {
                    continue;
                }
                for value in arg.get_possible_values() {
                    let name = value.get_name();
                    if ["true", "false"].contains(&name) {
                        continue;
                    }
                    for page in [&short, &long] {
                        assert!(page.contains(name), "no {name} in:\n{page}");
                    }
                }
            }
        }
    }

    #[test]
    fn pages_list_no_flag_there_is_not() {
        for (command, short, long) in pages() {
            for line in short.lines().chain(long.lines()) {
                let entry = line.trim_start();
                if line.starts_with("    ") && entry.starts_with('-') {
                    let words = entry.split_whitespace();
                    let long = words.take(2).find_map(|w| w.strip_prefix("--"));
                    let known = |name: &str| {
                        command
                            .get_arguments()
                            .any(|a| a.get_long() == Some(name))
                    };
                    assert!(long.is_none_or(known), "{line}");
                }
            }
        }
    }

    #[test]
    fn pages_fit_80_columns_and_the_short_one_a_screen() {
        for (_, short, long) in pages() {
            for line in short.lines().chain(long.lines()) {
                assert!(line.chars().count() <= 80, "{line}");
                assert_eq!(line, line.trim_end());
            }
            assert!(short.lines().count() <= 50, "{short}");
        }
    }
}
