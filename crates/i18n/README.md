# cv-i18n

Fluent bundles for the UI (`locales/en.ftl`, `locales/fr.ftl`).

To add a text: pick a stable kebab-case id grouped by prefix (`nav-`, `common-`, `settings-`...),
add it to BOTH files with the same id, same attributes and same `$variables`, then call
`i18n.t("your-id")` or `i18n.t_args("your-id", &[("name", Arg::from(..))])`.
`cargo test -p cv-i18n` checks that both files match and that every key used in the code exists.
