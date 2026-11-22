//! Text buffers for editing one rule in the GUI form.

use neatly_core::{ActionKind, ConflictPolicy, DateField, FileKind, RuleConfig};

fn opt(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_owned())
    }
}

/// Editable copy of a [`RuleConfig`], using plain strings for list and optional fields.
#[derive(Debug, Clone, Default)]
pub struct RuleForm {
    pub name: String,
    pub enabled: bool,
    /// One folder per line.
    pub sources: String,
    pub recursive: bool,
    pub max_depth: String,
    /// Comma separated.
    pub extensions: String,
    pub kinds: Vec<FileKind>,
    pub name_glob: String,
    pub name_regex: String,
    pub size_min: String,
    pub size_max: String,
    pub older_than: String,
    pub newer_than: String,
    pub date_field: DateField,
    pub action: ActionKind,
    pub destination: String,
    pub rename_to: String,
    pub on_conflict: ConflictPolicy,
    pub allow_delete: bool,
}

impl RuleForm {
    pub fn from_rule(r: &RuleConfig) -> RuleForm {
        RuleForm {
            name: r.name.clone(),
            enabled: r.enabled,
            sources: r.sources.join("\n"),
            recursive: r.recursive,
            max_depth: r.max_depth.map(|d| d.to_string()).unwrap_or_default(),
            extensions: r.extensions.join(", "),
            kinds: r.kinds.clone(),
            name_glob: r.name_glob.clone().unwrap_or_default(),
            name_regex: r.name_regex.clone().unwrap_or_default(),
            size_min: r.size_min.clone().unwrap_or_default(),
            size_max: r.size_max.clone().unwrap_or_default(),
            older_than: r.older_than.clone().unwrap_or_default(),
            newer_than: r.newer_than.clone().unwrap_or_default(),
            date_field: r.date_field,
            action: r.action,
            destination: r.destination.clone().unwrap_or_default(),
            rename_to: r.rename_to.clone().unwrap_or_default(),
            on_conflict: r.on_conflict,
            allow_delete: r.allow_delete,
        }
    }

    /// Writes the form back into `r`. Returns an error text for fields that cannot be
    /// stored (only `max_depth`, which must be a number); everything else is validated by
    /// the core when previewing.
    pub fn apply(&self, r: &mut RuleConfig) -> Result<(), String> {
        r.name = self.name.trim().to_owned();
        r.enabled = self.enabled;
        r.sources = self
            .sources
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        r.recursive = self.recursive;
        r.extensions = self
            .extensions
            .split([',', ' ', ';'])
            .map(|e| e.trim().trim_start_matches('.'))
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect();
        r.kinds = self.kinds.clone();
        r.name_glob = opt(&self.name_glob);
        r.name_regex = opt(&self.name_regex);
        r.size_min = opt(&self.size_min);
        r.size_max = opt(&self.size_max);
        r.older_than = opt(&self.older_than);
        r.newer_than = opt(&self.newer_than);
        r.date_field = self.date_field;
        r.action = self.action;
        r.destination = opt(&self.destination);
        r.rename_to = opt(&self.rename_to);
        r.on_conflict = self.on_conflict;
        r.allow_delete = self.allow_delete;
        match self.max_depth.trim() {
            "" => {
                r.max_depth = None;
                Ok(())
            }
            s => match s.parse::<usize>() {
                Ok(n) => {
                    r.max_depth = Some(n);
                    Ok(())
                }
                Err(_) => Err(format!("max_depth: {s:?} is not a whole number")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_roundtrip_keeps_rule() {
        let cfg =
            neatly_core::Config::from_toml(neatly_core::EXAMPLE_CONFIG, "x".as_ref()).unwrap();
        for rule in &cfg.rules {
            let mut copy = RuleConfig::default();
            RuleForm::from_rule(rule).apply(&mut copy).unwrap();
            assert_eq!(&copy, rule);
        }
    }

    #[test]
    fn lists_are_parsed_leniently() {
        let mut f = RuleForm::from_rule(&RuleConfig::default());
        f.extensions = ".pdf, DOCX;txt  md".into();
        f.sources = " ~/Downloads \n\n~/Desktop".into();
        f.max_depth = "x".into();
        let mut r = RuleConfig::default();
        assert!(f.apply(&mut r).is_err());
        assert_eq!(r.extensions, vec!["pdf", "DOCX", "txt", "md"]);
        assert_eq!(r.sources, vec!["~/Downloads", "~/Desktop"]);
    }
}
