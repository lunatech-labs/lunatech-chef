//! Settings from the environment, with the legacy names and defaults of
//! `src/main/resources/application.conf` and `logback.xml` (ADR-002 amendment 1).
//!
//! HOCON semantics reproduced: `key = default` then `key = ${?VAR}` means a variable that is
//! set, even to `""`, replaces the default. Keys with no default (`${...}` without `?`)
//! are required: the legacy refuses to start without them. `override.conf` is never read.
//! The lead owns this file.

use std::fmt;

/// A required variable is missing, or a value cannot be read as the legacy type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Missing(&'static str),
    Invalid { name: &'static str, value: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Missing(name) => {
                write!(f, "required environment variable {name} is not set")
            }
            ConfigError::Invalid { name, value } => write!(
                f,
                "environment variable {name} has an invalid value: {value:?}"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, PartialEq, Eq)]
pub struct DatabaseConfig {
    pub host: String,
    pub port: String,
    pub db: String,
    pub user: String,
    pub password: String,
    pub max_pool_size: u32,
}

/// A secret is never printed: a `{:?}` of the configuration (a stray `dbg!`, a log line added
/// later) must not leak the database password, the mail key, the Slack token or the signing secret.
const REDACTED: &str = "<redacted>";

impl std::fmt::Debug for DatabaseConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabaseConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("db", &self.db)
            .field("user", &self.user)
            .field("password", &REDACTED)
            .field("max_pool_size", &self.max_pool_size)
            .finish()
    }
}

impl std::fmt::Debug for MailerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailerConfig")
            .field("host", &self.host)
            .field("user", &REDACTED) // the legacy's user is the API key too (`application.conf:42`)
            .field("password", &REDACTED)
            .field("port", &self.port)
            .finish()
    }
}

impl std::fmt::Debug for SlackBotConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlackBotConfig")
            .field("enabled", &self.enabled)
            .field("token", &REDACTED)
            .field("signing_secret", &REDACTED)
            .field("cron", &self.cron)
            .field("public_url", &self.public_url)
            .field("api_base_url", &self.api_base_url)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JwtConfig {
    pub jwk_provider: String,
    pub issuer: String,
    pub client_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthlyReportEmailConfig {
    pub subject: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct MailerConfig {
    pub host: String,
    pub user: String,
    pub password: String,
    pub port: u16,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SlackBotConfig {
    pub enabled: bool,
    pub token: String,
    pub signing_secret: String,
    pub cron: String,
    pub public_url: String,
    /// New setting (IMP-1-11): a test seam so outbound Slack can be faked.
    pub api_base_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulerConfig {
    pub enabled: bool,
    pub cron: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// `ktor.environment`: read by the legacy and never used (`EnvironmentConfig.kt`).
    pub ktor_env: String,
    pub port: u16,
    pub database: DatabaseConfig,
    pub jwt: JwtConfig,
    pub monthly_report_email: MonthlyReportEmailConfig,
    pub mailer: MailerConfig,
    pub slackbot: SlackBotConfig,
    pub recurrent_schedules: SchedulerConfig,
    pub monthly_reports: SchedulerConfig,
    /// `LOGLEVEL` of `logback.xml`, default `INFO`.
    pub log_level: String,
}

impl Config {
    /// Reads the process environment.
    pub fn from_env() -> Result<Config, ConfigError> {
        Config::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads settings through `lookup`, which returns `Some` for a variable that is set.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        let opt =
            |name: &'static str, default: &str| lookup(name).unwrap_or_else(|| default.to_string());
        let req = |name: &'static str| lookup(name).ok_or(ConfigError::Missing(name));

        Ok(Config {
            ktor_env: opt("KTOR_ENV", "prod"),
            port: parse_int("PORT", &opt("PORT", "8080"))?,
            database: DatabaseConfig {
                host: req("POSTGRESQL_ADDON_HOST")?,
                port: req("POSTGRESQL_ADDON_PORT")?,
                db: req("POSTGRESQL_ADDON_DB")?,
                user: req("POSTGRESQL_ADDON_USER")?,
                password: req("POSTGRESQL_ADDON_PASSWORD")?,
                max_pool_size: parse_int(
                    "POSTGRES_MAX_POOL_SIZE",
                    &opt("POSTGRES_MAX_POOL_SIZE", "5"),
                )?,
            },
            jwt: JwtConfig {
                jwk_provider: opt(
                    "JWK_PROVIDER",
                    "https://keycloak.lunatech.com/realms/lunatech/protocol/openid-connect/certs",
                ),
                issuer: opt(
                    "JWK_ISSUER",
                    "https://keycloak.lunatech.com/realms/lunatech",
                ),
                client_id: opt("JWT_CLIENT_ID", "lunachef"),
            },
            monthly_report_email: MonthlyReportEmailConfig {
                subject: "Lunatech chef monthly report".to_string(),
                from: "chef@lunatech.nl".to_string(),
                to: opt("EMAIL_RECIPIENTS", "finance@lunatech.nl"),
            },
            mailer: MailerConfig {
                host: opt("MAILPACE_SMTP_SERVER", "smtp.mailpace.com"),
                // `user = ${?MAILPACE_API_KEY}` with no default: required (Application.kt:105).
                user: req("MAILPACE_API_KEY")?,
                password: req("MAILPACE_API_KEY")?,
                port: parse_int("SENDGRID_PORT", &opt("SENDGRID_PORT", "587"))?,
            },
            slackbot: SlackBotConfig {
                enabled: parse_bool("SLACKBOT_ENABLED", &opt("SLACKBOT_ENABLED", "false"))?,
                token: opt("SLACK_USER_TOKEN", ""),
                signing_secret: opt("SLACK_SIGNING_SECRET", ""),
                cron: opt("SLACKBOT_CRON", "0 0 10 ? * MON,TUE"),
                public_url: "https://lunch.lunatech.nl".to_string(),
                api_base_url: opt("SLACK_API_BASE_URL", "https://slack.com/api"),
            },
            recurrent_schedules: SchedulerConfig {
                enabled: parse_bool(
                    "RECURRENT_SCHEDULES_ENABLED",
                    &opt("RECURRENT_SCHEDULES_ENABLED", "false"),
                )?,
                cron: opt("RECURRENT_SCHEDULES_CRON", "0 0 1 ? * MON"),
            },
            monthly_reports: SchedulerConfig {
                enabled: parse_bool(
                    "MONTHLY_REPORTS_ENABLED",
                    &opt("MONTHLY_REPORTS_ENABLED", "false"),
                )?,
                cron: opt("MONTHLY_REPORTS_CRON", "0 0 2 1 * ?"),
            },
            log_level: opt("LOGLEVEL", "INFO"),
        })
    }
}

/// HOCON booleans: `true`/`false`, `yes`/`no`, `on`/`off`.
fn parse_bool(name: &'static str, value: &str) -> Result<bool, ConfigError> {
    match value {
        "true" | "yes" | "on" => Ok(true),
        "false" | "no" | "off" => Ok(false),
        _ => Err(ConfigError::Invalid {
            name,
            value: value.to_string(),
        }),
    }
}

fn parse_int<T: std::str::FromStr>(name: &'static str, value: &str) -> Result<T, ConfigError> {
    value.trim().parse::<T>().map_err(|_| ConfigError::Invalid {
        name,
        value: value.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn required() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("POSTGRESQL_ADDON_HOST", "db"),
            ("POSTGRESQL_ADDON_PORT", "5432"),
            ("POSTGRESQL_ADDON_DB", "chef"),
            ("POSTGRESQL_ADDON_USER", "u"),
            ("POSTGRESQL_ADDON_PASSWORD", "p"),
            ("MAILPACE_API_KEY", "k"),
        ])
    }

    fn load(env: &HashMap<&'static str, &'static str>) -> Result<Config, ConfigError> {
        Config::from_lookup(|n| env.get(n).map(|v| v.to_string()))
    }

    #[test]
    fn legacy_defaults() {
        let c = load(&required()).unwrap();
        assert_eq!(c.port, 8080);
        assert_eq!(c.database.max_pool_size, 5);
        assert_eq!(c.jwt.client_id, "lunachef");
        assert_eq!(
            c.jwt.issuer,
            "https://keycloak.lunatech.com/realms/lunatech"
        );
        assert_eq!(c.monthly_report_email.to, "finance@lunatech.nl");
        assert_eq!(
            c.monthly_report_email.subject,
            "Lunatech chef monthly report"
        );
        assert_eq!(c.mailer.host, "smtp.mailpace.com");
        assert_eq!(c.mailer.port, 587);
        assert!(!c.slackbot.enabled);
        assert_eq!(c.slackbot.cron, "0 0 10 ? * MON,TUE");
        assert_eq!(c.slackbot.public_url, "https://lunch.lunatech.nl");
        assert!(!c.recurrent_schedules.enabled);
        assert_eq!(c.recurrent_schedules.cron, "0 0 1 ? * MON");
        assert!(!c.monthly_reports.enabled);
        assert_eq!(c.monthly_reports.cron, "0 0 2 1 * ?");
        assert_eq!(c.log_level, "INFO");
        assert_eq!(
            c.jwt.jwk_provider,
            "https://keycloak.lunatech.com/realms/lunatech/protocol/openid-connect/certs"
        );
        assert_eq!(c.slackbot.token, "");
        assert_eq!(c.slackbot.signing_secret, "");
        assert_eq!(c.slackbot.api_base_url, "https://slack.com/api");
        assert_eq!(c.monthly_report_email.from, "chef@lunatech.nl");
        assert_eq!(c.ktor_env, "prod");
    }

    #[test]
    fn each_required_variable_is_required() {
        for name in required().keys() {
            let mut env = required();
            env.remove(name);
            assert_eq!(load(&env), Err(ConfigError::Missing(name)), "{name}");
        }
    }

    #[test]
    fn empty_string_overrides_the_default() {
        let mut env = required();
        env.insert("EMAIL_RECIPIENTS", "");
        env.insert("JWT_CLIENT_ID", "");
        let c = load(&env).unwrap();
        assert_eq!(c.monthly_report_email.to, "");
        assert_eq!(c.jwt.client_id, "");
    }

    #[test]
    fn hocon_booleans() {
        for (v, expected) in [
            ("true", true),
            ("yes", true),
            ("on", true),
            ("false", false),
            ("no", false),
            ("off", false),
        ] {
            let mut env = required();
            env.insert("SLACKBOT_ENABLED", v);
            assert_eq!(load(&env).unwrap().slackbot.enabled, expected, "{v}");
        }
        let mut env = required();
        env.insert("MONTHLY_REPORTS_ENABLED", "maybe");
        assert!(matches!(
            load(&env),
            Err(ConfigError::Invalid {
                name: "MONTHLY_REPORTS_ENABLED",
                ..
            })
        ));
    }

    #[test]
    fn overrides_are_read() {
        let mut env = required();
        env.insert("PORT", "9000");
        env.insert("POSTGRES_MAX_POOL_SIZE", "7");
        env.insert("SENDGRID_PORT", "2525");
        env.insert("RECURRENT_SCHEDULES_CRON", "30 * * ? * *");
        let c = load(&env).unwrap();
        assert_eq!(
            (c.port, c.database.max_pool_size, c.mailer.port),
            (9000, 7, 2525)
        );
        assert_eq!(c.recurrent_schedules.cron, "30 * * ? * *");
        env.insert("PORT", "eighty");
        assert!(matches!(
            load(&env),
            Err(ConfigError::Invalid { name: "PORT", .. })
        ));
    }

    #[test]
    fn debug_never_prints_a_secret() {
        let mut env = std::collections::HashMap::new();
        for (k, v) in [
            ("POSTGRESQL_ADDON_HOST", "h"),
            ("POSTGRESQL_ADDON_PORT", "5432"),
            ("POSTGRESQL_ADDON_DB", "d"),
            ("POSTGRESQL_ADDON_USER", "u"),
            ("POSTGRESQL_ADDON_PASSWORD", "db-secret-value"),
            ("MAILPACE_API_KEY", "mail-secret-value"),
            ("SLACK_USER_TOKEN", "slack-token-value"),
            ("SLACK_SIGNING_SECRET", "signing-secret-value"),
        ] {
            env.insert(k, v);
        }
        let c = Config::from_lookup(|n| env.get(n).map(|v| (*v).to_string())).unwrap();
        let shown = format!("{c:?}");
        for secret in [
            "db-secret-value",
            "mail-secret-value",
            "slack-token-value",
            "signing-secret-value",
        ] {
            assert!(!shown.contains(secret), "{secret} is printed: {shown}");
        }
        assert!(shown.contains("<redacted>"));
        // what is not secret is still shown
        assert!(shown.contains("smtp.mailpace.com"));
    }
}
