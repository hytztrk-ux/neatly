//! Expansion of `~` and environment variables in configured paths.

use std::path::PathBuf;

/// Source of the home directory and environment variables.
///
/// The real implementation is [`SystemEnvironment`]; tests provide their own so they never
/// depend on (or touch) the real home directory.
pub trait Environment: Send + Sync {
    /// The user's home directory.
    fn home_dir(&self) -> Option<PathBuf>;
    /// Value of an environment variable.
    fn var(&self, name: &str) -> Option<String>;
}

/// The process environment.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemEnvironment;

impl Environment for SystemEnvironment {
    fn home_dir(&self) -> Option<PathBuf> {
        dirs::home_dir()
    }
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// Expands a leading `~`, `$VAR`, `${VAR}` and `%VAR%` in `input`.
///
/// When `escape_braces` is true, `{` and `}` inside substituted values are doubled so the
/// result can still be parsed as a template.
pub fn expand_str(
    input: &str,
    env: &dyn Environment,
    escape_braces: bool,
) -> Result<String, String> {
    let esc = |s: &str| -> String {
        if escape_braces {
            s.replace('{', "{{").replace('}', "}}")
        } else {
            s.to_owned()
        }
    };
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    if rest == "~" || rest.starts_with("~/") || rest.starts_with("~\\") {
        let home = env
            .home_dir()
            .ok_or_else(|| "the home directory is unknown".to_owned())?;
        out.push_str(&esc(&home.to_string_lossy()));
        rest = &rest[1..];
    }

    let is_name_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let lookup = |name: &str| -> Result<String, String> {
        env.var(name)
            .ok_or_else(|| format!("environment variable {name} is not set"))
    };

    while let Some(c) = rest.chars().next() {
        if c == '$' {
            let after = &rest[1..];
            if let Some(inner) = after.strip_prefix('{') {
                let end = inner
                    .find('}')
                    .ok_or_else(|| "unterminated ${...}".to_owned())?;
                let name = &inner[..end];
                if name.is_empty() || !name.chars().all(is_name_char) {
                    return Err(format!("invalid variable name {name:?}"));
                }
                out.push_str(&esc(&lookup(name)?));
                rest = &inner[end + 1..];
                continue;
            }
            let len = after.chars().take_while(|&c| is_name_char(c)).count();
            if len > 0 {
                let name = &after[..len];
                out.push_str(&esc(&lookup(name)?));
                rest = &after[len..];
                continue;
            }
            out.push('$');
            rest = after;
            continue;
        }
        if c == '%' {
            let after = &rest[1..];
            if let Some(end) = after.find('%') {
                let name = &after[..end];
                if !name.is_empty() && name.chars().all(is_name_char) {
                    out.push_str(&esc(&lookup(name)?));
                    rest = &after[end + 1..];
                    continue;
                }
            }
            out.push('%');
            rest = after;
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Ok(out)
}

/// Expands `input` into a path (see [`expand_str`]).
pub fn expand_path(input: &str, env: &dyn Environment) -> Result<PathBuf, String> {
    expand_str(input, env, false).map(PathBuf::from)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A fake environment for tests.
    pub struct FakeEnv {
        pub home: Option<PathBuf>,
        pub vars: HashMap<String, String>,
    }

    impl Environment for FakeEnv {
        fn home_dir(&self) -> Option<PathBuf> {
            self.home.clone()
        }
        fn var(&self, name: &str) -> Option<String> {
            self.vars.get(name).cloned()
        }
    }

    fn env() -> FakeEnv {
        FakeEnv {
            home: Some(PathBuf::from("/home/ayse")),
            vars: HashMap::from([
                ("DATA".to_owned(), "/data".to_owned()),
                ("WEIRD".to_owned(), "a{b}".to_owned()),
            ]),
        }
    }

    #[test]
    fn tilde() {
        let e = env();
        assert_eq!(expand_str("~", &e, false).unwrap(), "/home/ayse");
        assert_eq!(
            expand_str("~/Downloads", &e, false).unwrap(),
            "/home/ayse/Downloads"
        );
        assert_eq!(expand_str("a/~/b", &e, false).unwrap(), "a/~/b");
        assert_eq!(expand_str("~user", &e, false).unwrap(), "~user");
    }

    #[test]
    fn variables() {
        let e = env();
        assert_eq!(expand_str("$DATA/x", &e, false).unwrap(), "/data/x");
        assert_eq!(expand_str("${DATA}x", &e, false).unwrap(), "/datax");
        assert_eq!(expand_str("%DATA%\\x", &e, false).unwrap(), "/data\\x");
        assert_eq!(expand_str("100%", &e, false).unwrap(), "100%");
        assert_eq!(expand_str("cost $ 5", &e, false).unwrap(), "cost $ 5");
        assert!(expand_str("$NOPE/x", &e, false).is_err());
        assert!(expand_str("${DATA", &e, false).is_err());
    }

    #[test]
    fn template_placeholders_survive_and_values_are_escaped() {
        let e = env();
        assert_eq!(
            expand_str("~/Pictures/{year}/{month}", &e, true).unwrap(),
            "/home/ayse/Pictures/{year}/{month}"
        );
        assert_eq!(
            expand_str("$WEIRD/{ext}", &e, true).unwrap(),
            "a{{b}}/{ext}"
        );
    }

    #[test]
    fn missing_home() {
        let e = FakeEnv {
            home: None,
            vars: HashMap::new(),
        };
        assert!(expand_str("~/x", &e, false).is_err());
    }
}
